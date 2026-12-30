use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_actions::{Action, ProjectId, Task, Tool};
use lumen_core::events::{AppEvent, SectionLabel};
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result};
use lumen_llm::{Ability, ChatRequest, Message, ModelAbilities, Tools, TurnStream};
use lumen_store::{
    AgentTask, AgentTaskEnd, AgentTaskLimits, AgentTaskSpent, AgentTaskState, ConnectionStatus,
    LOCAL_WORKSPACE, MessageStatus, Part, PartContent, Project, ProjectStatus, Repository, Role,
};
use reqwest::Url;
use serde_json::Value;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::spawn_blocking;

use crate::access::Caller;
use crate::agent::tools::{
    ListProjectFolder, OpenWebPage, ProjectFolder, ReadProjectFile, Scope, Writer,
};
use crate::agent::{
    AgentTool, Backs, CodeSpace, Connected, Ending, Event, Job, Kit, Limits, Model, Outcome, Proposal, Report,
    Stop,
};
use crate::engine::Engine;

pub const ENABLED: &str = "agent.enabled";
pub const MOST_RUNNING: u32 = 2;
pub const DEFAULT_LIMITS: AgentTaskLimits = AgentTaskLimits {
    steps: 20,
    seconds: 600,
    tokens: 200_000,
    micro_dollars: None,
};
pub const MOST_LIMITS: AgentTaskLimits = AgentTaskLimits {
    steps: 100,
    seconds: 3_600,
    tokens: 2_000_000,
    micro_dollars: None,
};

const MAX_TOKENS: u32 = 4096;
const TEMPERATURE: f32 = 0.2;
const SAVE_EVERY: Duration = Duration::from_millis(250);
const LOOK_EVERY: Duration = Duration::from_millis(500);
const CLOSE_AGAIN: Duration = Duration::from_millis(200);
const CLOSE_AT_LEAST_EVERY: Duration = Duration::from_secs(30);

pub fn switched_on(engine: &Engine) -> Result<()> {
    match engine.store.setting(ENABLED)?.as_deref() {
        Some("true") => Ok(()),
        _ => Err(Error::Forbidden("agent tasks are switched off".into())),
    }
}

#[derive(Debug, Clone)]
pub struct Basis {
    pub caller: Caller,
    pub conversation: String,
    pub project: Project,
    pub folder: Option<String>,
    pub repository: Option<Repository>,
    pub connection: String,
    pub model: String,
    pub provider: String,
    pub host: Option<String>,
    pub local: bool,
}

impl Basis {
    pub async fn of(
        engine: &Engine,
        caller: &Caller,
        conversation: &str,
        chosen: Option<&str>,
        repository: Option<&str>,
    ) -> Result<Self> {
        switched_on(engine)?;
        let conversation = engine.writable_conversation(caller, conversation)?;
        let project = engine.readable_project(caller, &conversation.project_id)?;
        if project.status != ProjectStatus::Active {
            return Err(Error::Conflict("the project is archived".into()));
        }
        let connection = chosen
            .or(project.default_connection_id.as_deref())
            .ok_or_else(|| Error::Invalid("choose a model connection for this task".into()))?;
        engine.check_connection(caller, connection)?;
        let saved = engine
            .store
            .connection(LOCAL_WORKSPACE, connection)?
            .ok_or_else(|| Error::NotFound(format!("connection '{connection}'")))?;
        let works = serde_json::from_value::<ModelAbilities>(saved.capabilities.clone())
            .is_ok_and(|found| found.tools == Ability::Works);
        if !works {
            return Err(Error::Invalid(
                "this model was not shown to work with tools; test the connection or choose another"
                    .into(),
            ));
        }
        let offer = engine
            .llm
            .offers(project.llm_policy)
            .await
            .into_iter()
            .find(|offer| offer.provider == saved.id)
            .filter(|offer| offer.local || project.llm_policy == LlmPolicy::RemoteAllowed)
            .ok_or_else(|| {
                Error::Policy(
                    "this model cannot be reached, or the project's policy does not allow it"
                        .into(),
                )
            })?;
        let folder = engine
            .store
            .project_folder(LOCAL_WORKSPACE, &project.id)?
            .map(|record| record.path);
        let repository = repository
            .map(|id| usable_repository(engine, caller, &project.id, id))
            .transpose()?;
        Ok(Self {
            caller: caller.clone(),
            repository,
            conversation: conversation.id,
            project,
            folder,
            host: (!offer.local)
                .then(|| engine.address_of(&saved))
                .transpose()?
                .as_deref()
                .and_then(host_of),
            connection: saved.id,
            model: offer.model,
            provider: saved.provider,
            local: offer.local,
        })
    }

    fn still_holds(&self, engine: &Engine) -> Result<()> {
        switched_on(engine)?;
        let caller = engine
            .current(&self.caller)
            .ok_or_else(|| Error::Forbidden("this key is no longer valid".into()))?;
        engine.writable_conversation(&caller, &self.conversation)?;
        let project = engine.readable_project(&caller, &self.project.id)?;
        let changed = |what: &str| Err(Error::Conflict(format!("{what} changed")));
        if project.status != ProjectStatus::Active {
            return changed("the project's status");
        }
        if project.llm_policy != self.project.llm_policy {
            return changed("the model policy of the project");
        }
        let folder = engine
            .store
            .project_folder(LOCAL_WORKSPACE, &project.id)?
            .map(|record| record.path);
        if folder != self.folder {
            return changed("the folder of the project");
        }
        if let Some(chosen) = &self.repository
            && !usable_repository(engine, &caller, &project.id, &chosen.id)
                .is_ok_and(|now| now == *chosen)
        {
            return changed("the repository, or the right to use it,");
        }
        engine.check_connection(&caller, &self.connection)?;
        let saved = engine.store.connection(LOCAL_WORKSPACE, &self.connection)?;
        match saved {
            Some(saved)
                if saved.status == ConnectionStatus::Working
                    && saved.model().is_none_or(|model| model == self.model) =>
            {
                Ok(())
            }
            _ => changed("the model connection"),
        }
    }

    pub fn described(&self) -> impl Iterator<Item = &str> {
        [
            self.project.accepted_goal(),
            self.project.accepted_instructions(),
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
    }

    fn run_policy(&self) -> LlmPolicy {
        if self.local {
            LlmPolicy::LocalOnly
        } else {
            LlmPolicy::RemoteAllowed
        }
    }

    fn folder(&self, engine: &Engine) -> Result<Option<ProjectFolder>> {
        self.folder
            .as_deref()
            .map(|path| engine.project_folder(path.as_ref()))
            .transpose()
    }

    pub async fn tools(&self, engine: &Arc<Engine>) -> Result<Vec<Arc<dyn AgentTool>>> {
        let mut tools = Scope {
            engine: Arc::clone(engine),
            caller: self.caller.clone(),
            project: self.project.id.clone(),
            run_policy: self.run_policy(),
        }
        .tools()
        .await;
        if let Some(folder) = self.folder(engine)? {
            tools.push(Arc::new(ReadProjectFile(folder.clone())));
            tools.push(Arc::new(ListProjectFolder(folder.clone())));
            let changes = Arc::clone(&engine.changes);
            tools.extend(Writer { folder, changes }.tools());
        }
        tools.push(Arc::new(OpenWebPage));
        Ok(tools)
    }
}

fn usable_repository(
    engine: &Engine,
    caller: &Caller,
    project: &str,
    id: &str,
) -> Result<Repository> {
    caller.require(Role::Admin)?;
    let repository = engine.store.repository(LOCAL_WORKSPACE, id)?;
    if repository.project_id != project {
        return Err(Error::NotFound(format!("repository '{id}'")));
    }
    Ok(repository)
}

fn host_of(address: &str) -> Option<String> {
    Url::parse(address).ok()?.host_str().map(str::to_owned)
}

#[derive(Clone)]
struct Guard {
    engine: Arc<Engine>,
    basis: Arc<Basis>,
    broken: Arc<Mutex<Option<String>>>,
    stop: Stop,
}

impl Guard {
    fn check(&self) -> Result<()> {
        self.basis.still_holds(&self.engine).inspect_err(|error| {
            self.broken
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get_or_insert_with(|| error.to_string());
            self.stop.press();
        })
    }

    fn sound(&self) -> bool {
        self.check().is_ok() && self.broken().is_none()
    }

    fn broken(&self) -> Option<String> {
        self.broken
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Model for Guard {
    fn turn<'a>(
        &'a self,
        request: ChatRequest,
        tools: &'a Tools,
    ) -> BoxFuture<'a, Result<TurnStream>> {
        async move {
            self.check()?;
            Connected {
                client: &self.engine.llm,
                provider: self.basis.connection.clone(),
                model: Some(self.basis.model.clone()),
                policy: self.basis.run_policy(),
            }
            .turn(request, tools)
            .await
        }
        .boxed()
    }
}

struct Guarded {
    tool: Arc<dyn AgentTool>,
    guard: Guard,
}

impl AgentTool for Guarded {
    fn tool(&self) -> Tool {
        self.tool.tool()
    }

    fn description(&self) -> &str {
        self.tool.description()
    }

    fn parameters(&self) -> Value {
        self.tool.parameters()
    }

    fn propose(&self, input: Value) -> std::result::Result<Proposal, String> {
        self.guard.check().map_err(|error| error.to_string())?;
        self.tool.propose(input)
    }

    fn run(self: Arc<Self>, id: String, action: Action) -> BoxFuture<'static, Outcome> {
        match self.guard.check() {
            Ok(()) => Arc::clone(&self.tool).run(id, action),
            Err(error) => async move { Outcome::Failed(error.to_string()) }.boxed(),
        }
    }

    fn brings_outside_text(&self) -> bool {
        self.tool.brings_outside_text()
    }

    fn backs(&self) -> Backs {
        self.tool.backs()
    }

    fn is_described_by_outside_text(&self) -> bool {
        self.tool.is_described_by_outside_text()
    }

    fn repeats(&self, id: &str, action: &Action) -> Option<Action> {
        self.tool.repeats(id, action)
    }
}

pub fn start(
    engine: &Arc<Engine>,
    stops: &mut HashMap<String, Stop>,
    basis: Basis,
    task: AgentTask,
    text: String,
) {
    let stop = Stop::default();
    stops.insert(task.id.clone(), stop.clone());
    let guard = Guard {
        engine: Arc::clone(engine),
        basis: Arc::new(basis),
        broken: Arc::default(),
        stop,
    };
    let (events, received) = mpsc::unbounded_channel();
    let question = text.clone();
    let running = {
        let guard = guard.clone();
        let task = task.clone();
        async move {
            let job = job(&guard, &task, text, events).await?;
            guard.engine.agent.run(&guard, job).await
        }
    };
    tokio::spawn(see_through(guard, task, question, received, running));
}

struct Listed {
    engine: Arc<Engine>,
    task: String,
}

impl Drop for Listed {
    fn drop(&mut self) {
        self.engine.agent_stops().remove(&self.task);
        changed(&self.engine, &self.task);
    }
}

fn not_checked(said: &str) -> Vec<Part> {
    if said.is_empty() {
        return Vec::new();
    }
    vec![Part::Known(PartContent::Section {
        label: SectionLabel::Unchecked,
        text: said.to_owned(),
    })]
}

async fn see_through(
    guard: Guard,
    task: AgentTask,
    question: String,
    events: UnboundedReceiver<Event>,
    running: impl Future<Output = Result<Report>>,
) {
    let _listed = Listed {
        engine: Arc::clone(&guard.engine),
        task: task.id.clone(),
    };
    let mut progress = Progress::new(&guard.engine, &task);
    let mut ran = AssertUnwindSafe(progress.follow(&guard, events, running))
        .catch_unwind()
        .await
        .unwrap_or_else(|_| Err(Error::Storage("the task broke off".into())));
    let mut wait = CLOSE_AGAIN;
    let answer = progress.answer(&guard, &mut ran, question).await;
    let broken = guard.broken();
    while let Err(error) = progress.close(&ran, broken.as_deref(), &answer) {
        tracing::warn!(task = %task.id, %error, "an agent task could not be closed yet");
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(CLOSE_AT_LEAST_EVERY);
    }
}

pub fn changed(engine: &Engine, task: &str) {
    engine.events.publish(AppEvent::AgentTask {
        task_id: task.to_owned(),
    });
}

fn of_task(task: &AgentTask) -> Task {
    Task::new(ProjectId::new(&task.project_id), &task.id)
}

async fn job(
    guard: &Guard,
    task: &AgentTask,
    text: String,
    events: UnboundedSender<Event>,
) -> Result<Job> {
    let basis = &guard.basis;
    let mut tools = basis.tools(&guard.engine).await?;
    if let Some(repository) = basis.repository.clone() {
        let (engine, task) = (Arc::clone(&guard.engine), of_task(task));
        let code = spawn_blocking(move || CodeSpace::make(&engine, task, &repository)?.tools())
            .await
            .map_err(|_| Error::Storage("the working copy could not be made".into()))??;
        tools.extend(code);
    }
    let tools = tools.into_iter().map(|tool| {
        let guard = guard.clone();
        Arc::new(Guarded { tool, guard }) as Arc<dyn AgentTool>
    });
    let project: Vec<_> = basis.described().map(Message::system).collect();
    Ok(Job {
        task: of_task(task),
        asked_by: basis.caller.principal(),
        messages_hold_outside_text: !project.is_empty(),
        messages: project.into_iter().chain([Message::user(text)]).collect(),
        kit: Kit::new(tools)?,
        limits: Limits {
            steps: task.limits.steps,
            time: Duration::from_secs(task.limits.seconds),
            tokens: task.limits.tokens,
            spend: None,
        },
        max_tokens: MAX_TOKENS,
        temperature: TEMPERATURE,
        stop: guard.stop.clone(),
        events,
    })
}

struct Progress {
    engine: Arc<Engine>,
    task: AgentTask,
    text: String,
    spent: AgentTaskSpent,
    saved: Instant,
    unsaved: bool,
}

impl Progress {
    fn new(engine: &Arc<Engine>, task: &AgentTask) -> Self {
        Self {
            engine: Arc::clone(engine),
            task: task.clone(),
            text: String::new(),
            spent: AgentTaskSpent::default(),
            saved: Instant::now(),
            unsaved: false,
        }
    }

    async fn follow(
        &mut self,
        guard: &Guard,
        mut events: UnboundedReceiver<Event>,
        running: impl Future<Output = Result<Report>>,
    ) -> Result<Report> {
        let mut look = tokio::time::interval(LOOK_EVERY);
        tokio::pin!(running);
        loop {
            tokio::select! {
                biased;
                Some(event) = events.recv() => self.take(guard, event),
                ran = &mut running => {
                    while let Ok(event) = events.try_recv() {
                        self.take(guard, event);
                    }
                    return ran;
                }
                _ = look.tick() => self.look(guard),
            }
        }
    }

    fn take(&mut self, guard: &Guard, event: Event) {
        match event {
            Event::Text(text) => {
                self.text.push_str(&text);
                self.unsaved = true;
                if self.saved.elapsed() >= SAVE_EVERY {
                    self.save();
                }
            }
            Event::Action(_) => changed(&self.engine, &self.task.id),
            Event::Spent(spent) => {
                self.spent = AgentTaskSpent {
                    steps: spent.steps,
                    input_tokens: spent.input,
                    output_tokens: spent.output,
                };
                self.note(guard);
                changed(&self.engine, &self.task.id);
            }
            Event::Asked(_) => {
                self.save();
                changed(&self.engine, &self.task.id);
            }
            Event::Plan(_) | Event::Rejected { .. } => {
                if !self.text.ends_with('\n') && !self.text.is_empty() {
                    self.text.push('\n');
                }
            }
        }
    }

    fn look(&mut self, guard: &Guard) {
        if guard.check().is_err() {
            return;
        }
        self.note(guard);
        if self.unsaved {
            self.save();
        }
    }

    fn note(&self, guard: &Guard) {
        match self
            .engine
            .store
            .note_agent_progress(LOCAL_WORKSPACE, &self.task.id, self.spent)
        {
            Ok(true) => guard.stop.press(),
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "an agent task could not be looked up"),
        }
    }

    fn save(&mut self) {
        self.saved = Instant::now();
        self.unsaved = false;
        let saved = self.engine.store.save_message_parts(
            LOCAL_WORKSPACE,
            &self.task.answer_id,
            &[Part::text(&self.text)],
        );
        match saved {
            Ok(()) => changed(&self.engine, &self.task.id),
            Err(error) => tracing::debug!(%error, "the text of an agent task was not saved"),
        }
    }

    async fn answer(
        &mut self,
        guard: &Guard,
        ran: &mut Result<Report>,
        question: String,
    ) -> Vec<Part> {
        let model_text = ran.as_ref().map_or("", |report| &report.model_text);
        let said = if model_text.trim().is_empty() {
            &self.text
        } else {
            model_text
        }
        .trim()
        .to_owned();
        let unchecked = || not_checked(&said);
        let Ok(report) = ran else {
            return unchecked();
        };
        if report.ending != Ending::Answered || !guard.sound() {
            return unchecked();
        }
        let engine = Arc::clone(&self.engine);
        let policy = guard.basis.run_policy();
        let checking = checked::checked(&engine, policy, question, &said, &report.read);
        tokio::pin!(checking);
        let mut look = tokio::time::interval(LOOK_EVERY);
        loop {
            tokio::select! {
                biased;
                () = guard.stop.pressed() => {
                    report.ending = Ending::Stopped;
                    return unchecked();
                }
                parts = &mut checking => {
                    return if guard.sound() { parts } else { unchecked() };
                }
                _ = look.tick() => self.look(guard),
            }
        }
    }

    fn close(&self, ran: &Result<Report>, broken: Option<&str>, answer: &[Part]) -> Result<()> {
        let store = &self.engine.store;
        let open = store
            .agent_task(LOCAL_WORKSPACE, &self.task.id)?
            .is_some_and(|task| task.state == AgentTaskState::Running);
        if !open {
            return Ok(());
        }
        let (mut ending, mut note, spent) = match ran {
            Ok(report) => {
                let (ending, note) = ending(&report.ending);
                let spent = AgentTaskSpent {
                    steps: report.spent.steps,
                    input_tokens: report.spent.input,
                    output_tokens: report.spent.output,
                };
                (ending, note, spent)
            }
            Err(error) => ("failed", error.to_string(), self.spent),
        };
        if let Some(reason) = broken {
            ending = "changed";
            note = reason.to_owned();
        }
        let status = match ending {
            "answered" => MessageStatus::Done,
            "stopped" => MessageStatus::Stopped,
            _ => MessageStatus::Failed,
        };
        let end = AgentTaskEnd {
            ending,
            note: &note,
            answer,
            status,
            spent,
        };
        store.finish_agent_task(LOCAL_WORKSPACE, &self.task.id, &end)
    }
}

fn ending(ending: &Ending) -> (&'static str, String) {
    match ending {
        Ending::Answered => ("answered", String::new()),
        Ending::Stopped => ("stopped", String::new()),
        Ending::StepLimit => ("step_limit", String::new()),
        Ending::TimeLimit => ("time_limit", String::new()),
        Ending::CostLimit => ("cost_limit", String::new()),
        Ending::ModelFailed(error) => ("model_failed", error.clone()),
    }
}

mod checked;
#[cfg(test)]
mod tests;
