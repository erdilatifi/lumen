use std::sync::Arc;
use std::time::Duration;

use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use lumen_actions::{ProjectId, Task};
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result, now_ms};
use lumen_llm::Message;
use lumen_store::{
    LOCAL_WORKSPACE, MadeBy, NewOutput, NewSchedule, NewVersion, OutputCheck, OutputKind, Repeats,
    Role, Schedule,
};
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use crate::access::Caller;
use crate::agent::tools::Scope;
use crate::agent::{Connected, Ending, Job, Kit, Limits, Model, Stop};
use crate::engine::Engine;

const DAY_MS: i64 = 24 * 60 * 60 * 1_000;
const LOOKS_EVERY: Duration = Duration::from_secs(30);
const MOST_INSTRUCTION_BYTES: usize = 8 * 1024;
const MOST_MINUTES: u32 = 60;
const MOST_STEPS: u32 = 50;
const MOST_TOKENS: u64 = 200_000;
const MOST_ANSWER_TOKENS: u32 = 2_048;
const TITLE_CHARS: usize = 80;

const RULES: &str = "This task runs on a schedule while the user is away. \
You can only read. Write the result as your answer; it is saved as a draft for the user.";

pub fn check(engine: &Engine, task: &NewSchedule) -> Result<()> {
    if task.instruction.trim().is_empty() || task.instruction.len() > MOST_INSTRUCTION_BYTES {
        return Err(Error::Invalid(
            "a scheduled task needs an instruction of at most 8 KiB".into(),
        ));
    }
    if !(1..=MOST_MINUTES).contains(&task.max_minutes)
        || !(1..=MOST_STEPS).contains(&task.max_steps)
    {
        return Err(Error::Invalid(format!(
            "a scheduled task needs a limit of 1 to {MOST_MINUTES} minutes and of 1 to {MOST_STEPS} steps"
        )));
    }
    on_this_computer(engine, &task.provider)?;
    zone(&task.time_zone).map(drop)
}

fn on_this_computer(engine: &Engine, provider: &str) -> Result<()> {
    let local = engine
        .llm
        .statuses()
        .iter()
        .any(|p| p.local && (p.name == provider || (provider == "default" && !p.named_only)));
    if !local {
        return Err(Error::Invalid(
            "a scheduled task runs only on a model on this computer".into(),
        ));
    }
    Ok(())
}

fn zone(name: &str) -> Result<TimeZone> {
    TimeZone::get(name).map_err(|_| Error::Invalid(format!("unknown time zone '{name}'")))
}

fn following(task: &NewSchedule, after: i64) -> Result<Option<i64>> {
    let period = match task.repeats {
        Repeats::Once => return Ok(None),
        Repeats::Daily => 1,
        Repeats::Weekly => 7,
    };
    let beyond = |_| Error::Invalid("this time is out of range".into());
    let first = Timestamp::from_millisecond(task.starts_at)
        .map_err(beyond)?
        .to_zoned_datetime(zone(&task.time_zone)?);
    let passed = after.saturating_sub(task.starts_at).max(0) / (period * DAY_MS);
    let mut count = passed.saturating_sub(1);
    loop {
        let at = first
            .checked_add((count * period).days())
            .map_err(beyond)?
            .timestamp()
            .as_millisecond();
        if at > after {
            return Ok(Some(at));
        }
        count += 1;
    }
}

pub fn first_run(task: &NewSchedule, now: i64) -> Result<i64> {
    if task.starts_at >= now {
        return Ok(task.starts_at);
    }
    Ok(following(task, now)?.unwrap_or(now))
}

pub fn spawn(engine: Arc<Engine>) {
    tokio::spawn(async move {
        let mut ticks = tokio::time::interval(LOOKS_EVERY);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            ticks.tick().await;
            let looked = run_due(&engine, now_ms, |due| Connected {
                client: &engine.llm,
                provider: due.task.provider.clone(),
                model: None,
                policy: LlmPolicy::LocalOnly,
            });
            if let Err(error) = looked.await {
                tracing::warn!(%error, "scheduled tasks were not run");
            }
        }
    });
}

async fn run_due<M: Model>(
    engine: &Arc<Engine>,
    clock: impl Fn() -> i64,
    model: impl Fn(&Schedule) -> M,
) -> Result<()> {
    for due in engine.store.due_schedules(LOCAL_WORKSPACE, clock())? {
        if let Err(error) = run_one(engine, &due, clock(), &model).await {
            tracing::warn!(%error, schedule = %due.id, "a scheduled task was not run");
        }
    }
    Ok(())
}

async fn run_one<M: Model>(
    engine: &Arc<Engine>,
    due: &Schedule,
    now: i64,
    model: &impl Fn(&Schedule) -> M,
) -> Result<()> {
    let next = match following(&due.task, now) {
        Ok(next) => next,
        Err(error) => return switch_off(engine, due, &error),
    };
    if !engine
        .store
        .claim_schedule(LOCAL_WORKSPACE, due, next, now)?
    {
        return Ok(());
    }
    let note = match run(engine, &model(due), due, now).await {
        Ok(note) => note,
        Err(error) => error.to_string(),
    };
    engine
        .store
        .finish_schedule(LOCAL_WORKSPACE, &due.id, &note)
}

fn switch_off(engine: &Engine, due: &Schedule, why: &Error) -> Result<()> {
    engine.store.disable_schedule(LOCAL_WORKSPACE, &due.id)?;
    engine
        .store
        .finish_schedule(LOCAL_WORKSPACE, &due.id, &why.to_string())
}

fn maker(engine: &Engine, created_by: &str) -> Result<Caller> {
    let caller = match created_by.strip_prefix("key:") {
        Some(id) => Caller::Key {
            id: id.to_owned(),
            groups: Vec::new(),
            role: Role::Reader,
        },
        None if created_by == Caller::Owner.principal() => Caller::Owner,
        None => return Err(Error::Forbidden("nobody known made this task".into())),
    };
    let caller = engine
        .current(&caller)
        .ok_or_else(|| Error::Forbidden("the key that made this task is not valid".into()))?;
    caller.require(Role::Editor)?;
    Ok(caller)
}

fn allowed(engine: &Engine, due: &Schedule) -> Result<Caller> {
    let caller = maker(engine, &due.created_by)?;
    engine.writable_project(&caller, &due.project_id)?;
    engine.store.schedule(LOCAL_WORKSPACE, &due.id)?;
    Ok(caller)
}

async fn run(engine: &Arc<Engine>, model: &dyn Model, due: &Schedule, now: i64) -> Result<String> {
    let caller = allowed(engine, due)?;
    on_this_computer(engine, &due.task.provider)?;
    let scope = Scope {
        engine: engine.clone(),
        caller,
        project: due.project_id.clone(),
        run_policy: LlmPolicy::LocalOnly,
    };
    let (events, _received) = mpsc::unbounded_channel();
    let job = Job {
        task: Task::new(
            ProjectId::new(due.project_id.clone()),
            format!("schedule:{}:{now}", due.id),
        ),
        asked_by: due.created_by.clone(),
        messages: vec![
            Message::system(RULES),
            Message::user(due.task.instruction.clone()),
        ],
        messages_hold_outside_text: false,
        kit: Kit::new(scope.tools().await)?,
        limits: Limits {
            steps: due.task.max_steps,
            time: Duration::from_secs(u64::from(due.task.max_minutes) * 60),
            tokens: MOST_TOKENS,
            spend: None,
        },
        max_tokens: MOST_ANSWER_TOKENS,
        temperature: 0.2,
        stop: Stop::default(),
        events,
    };
    let report = engine.agent.run(model, job).await?;
    let text = report.model_text.trim();
    if report.ending != Ending::Answered || text.is_empty() {
        return Ok(format!("no draft: {}", told(&report.ending)));
    }
    let title = due
        .task
        .instruction
        .trim()
        .lines()
        .next()
        .unwrap_or_default();
    let output = NewOutput {
        project_id: due.project_id.clone(),
        conversation_id: None,
        kind: OutputKind::Document,
        title: title.chars().take(TITLE_CHARS).collect(),
        first: NewVersion {
            content: text.to_owned(),
            made_by: MadeBy::Model,
            message_id: None,
            checked: OutputCheck::NotChecked,
            llm_policy: Some(LlmPolicy::LocalOnly),
            after: None,
        },
    };
    allowed(engine, due)?;
    engine
        .store
        .create_output(LOCAL_WORKSPACE, &output, &due.created_by)?;
    Ok("a draft is saved".into())
}

fn told(ending: &Ending) -> String {
    match ending {
        Ending::Answered => "the model gave no text".into(),
        Ending::Stopped => "the run was stopped".into(),
        Ending::StepLimit => "the step limit was reached".into(),
        Ending::TimeLimit => "the time limit was reached".into(),
        Ending::CostLimit => "the token limit was reached".into(),
        Ending::ModelFailed(reason) => format!("the model failed: {reason}"),
    }
}

#[cfg(test)]
mod tests;
