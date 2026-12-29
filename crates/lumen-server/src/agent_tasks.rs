use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_actions::{Action, ProjectId, Task, Tool};
use lumen_core::events::AppEvent;
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result};
use lumen_llm::{Ability, ChatRequest, Message, ModelAbilities, Tools, TurnStream};
use lumen_store::{
    ActionRecord, AgentTask, AgentTaskLimits, AgentTaskSpent, AgentTaskState, ConnectionStatus,
    LOCAL_WORKSPACE, MessageStatus, Part, Project, ProjectStatus,
};
use serde_json::Value;
use tokio::sync::mpsc::{self, UnboundedReceiver};

use crate::access::Caller;
use crate::agent::tools::{
    ListProjectFolder, OpenWebPage, ProjectFolder, ReadProjectFile, Scope, Writer,
};
use crate::agent::{
    AgentTool, Connected, Ending, Event, Job, Kit, Limits, Model, Outcome, Proposal, Report, Stop,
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
    pub connection: String,
    pub model: String,
    pub local: bool,
}

impl Basis {
    pub async fn of(
        engine: &Engine,
        caller: &Caller,
        conversation: &str,
        chosen: Option<&str>,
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
        Ok(Self {
            caller: caller.clone(),
            conversation: conversation.id,
            project,
            folder,
            connection: saved.id,
            model: offer.model,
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

    pub fn tools(&self, engine: &Arc<Engine>) -> Result<Vec<Arc<dyn AgentTool>>> {
        let mut tools = Scope {
            engine: Arc::clone(engine),
            caller: self.caller.clone(),
            project: self.project.id.clone(),
            run_policy: self.run_policy(),
        }
        .tools();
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
}

pub fn start(engine: &Arc<Engine>, basis: Basis, task: AgentTask, text: String) {
    let stop = Stop::default();
    engine.agent_stops().insert(task.id.clone(), stop.clone());
    let guard = Guard {
        engine: Arc::clone(engine),
        basis: Arc::new(basis),
        broken: Arc::default(),
        stop,
    };
    let engine = Arc::clone(engine);
    tokio::spawn(async move {
        let mut progress = Progress::new(&engine, &task);
        let ran = run(&engine, &guard, &task, text, &mut progress).await;
        if let Err(error) = progress.finish(ran, guard.broken()) {
            tracing::warn!(task = %task.id, %error, "an agent task could not be closed");
        }
        engine.agent_stops().remove(&task.id);
        changed(&engine, &task.id);
    });
}

pub fn changed(engine: &Engine, task: &str) {
    engine.events.publish(AppEvent::AgentTask {
        task_id: task.to_owned(),
    });
}

fn of_task(task: &AgentTask) -> Task {
    Task::new(ProjectId::new(&task.project_id), &task.id)
}

async fn run(
    engine: &Arc<Engine>,
    guard: &Guard,
    task: &AgentTask,
    text: String,
    progress: &mut Progress,
) -> Result<Report> {
    let basis = &guard.basis;
    let tools = basis.tools(engine)?.into_iter().map(|tool| {
        let guard = guard.clone();
        Arc::new(Guarded { tool, guard }) as Arc<dyn AgentTool>
    });
    let project = [&basis.project.goal, &basis.project.instructions]
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .map(Message::system)
        .collect::<Vec<_>>();
    let (events, received) = mpsc::unbounded_channel();
    let job = Job {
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
    };
    progress
        .follow(guard, received, engine.agent.run(guard, job))
        .await
}

struct Progress {
    engine: Arc<Engine>,
    task: AgentTask,
    text: String,
    steps: u32,
    saved: Instant,
    unsaved: bool,
}

impl Progress {
    fn new(engine: &Arc<Engine>, task: &AgentTask) -> Self {
        Self {
            engine: Arc::clone(engine),
            task: task.clone(),
            text: String::new(),
            steps: 0,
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
                Some(event) = events.recv() => self.take(event),
                ran = &mut running => {
                    while let Ok(event) = events.try_recv() {
                        self.take(event);
                    }
                    return ran;
                }
                _ = look.tick() => self.look(guard),
            }
        }
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Text(text) => {
                self.text.push_str(&text);
                self.unsaved = true;
                if self.saved.elapsed() >= SAVE_EVERY {
                    self.save();
                }
            }
            Event::Action(_) => {
                self.steps += 1;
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
        let spent = AgentTaskSpent {
            steps: self.steps,
            ..Default::default()
        };
        match self
            .engine
            .store
            .note_agent_progress(LOCAL_WORKSPACE, &self.task.id, spent)
        {
            Ok(true) => guard.stop.press(),
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "an agent task could not be looked up"),
        }
        if self.unsaved {
            self.save();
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

    fn finish(self, ran: Result<Report>, broken: Option<String>) -> Result<()> {
        let store = &self.engine.store;
        let open = store
            .agent_task(LOCAL_WORKSPACE, &self.task.id)?
            .is_some_and(|task| task.state == AgentTaskState::Running);
        if !open {
            return Ok(());
        }
        let actions = store.actions_of_task(LOCAL_WORKSPACE, &of_task(&self.task))?;
        let (ending, mut note, model_text, spent) = match ran {
            Ok(report) => {
                let (ending, note) = ending(report.ending);
                let spent = AgentTaskSpent {
                    steps: report.spent.steps,
                    input_tokens: report.spent.input,
                    output_tokens: report.spent.output,
                };
                (ending, note, report.model_text, spent)
            }
            Err(error) => {
                let spent = AgentTaskSpent {
                    steps: self.steps,
                    ..Default::default()
                };
                ("failed", error.to_string(), String::new(), spent)
            }
        };
        let mut ending = ending;
        if let Some(reason) = broken {
            ending = "changed";
            note = reason;
        }
        let model_text = if model_text.trim().is_empty() {
            self.text
        } else {
            model_text
        };
        let status = match ending {
            "answered" => MessageStatus::Done,
            "stopped" => MessageStatus::Stopped,
            _ => MessageStatus::Failed,
        };
        let answer = answer_text(&model_text, ending, &note, &actions);
        store.finish_message(
            LOCAL_WORKSPACE,
            &self.task.answer_id,
            &[Part::text(answer)],
            status,
            None,
        )?;
        store.finish_agent_task(LOCAL_WORKSPACE, &self.task.id, ending, &note, spent)
    }
}

fn ending(ending: Ending) -> (&'static str, String) {
    match ending {
        Ending::Answered => ("answered", String::new()),
        Ending::Stopped => ("stopped", String::new()),
        Ending::StepLimit => ("step_limit", String::new()),
        Ending::TimeLimit => ("time_limit", String::new()),
        Ending::CostLimit => ("cost_limit", String::new()),
        Ending::ModelFailed(error) => ("model_failed", error),
    }
}

fn answer_text(model_text: &str, ending: &str, note: &str, actions: &[ActionRecord]) -> String {
    let mut parts = Vec::new();
    if !model_text.trim().is_empty() {
        parts.push(model_text.trim().to_owned());
    }
    let why = match ending {
        "answered" => None,
        "stopped" => Some("The task was stopped.".to_owned()),
        "step_limit" => Some("The task reached its limit of steps.".to_owned()),
        "time_limit" => Some("The task reached its time limit.".to_owned()),
        "cost_limit" => Some("The task reached its limit of tokens.".to_owned()),
        _ => Some(format!("The task ended early: {note}")),
    };
    parts.extend(why);
    if !actions.is_empty() {
        let list: Vec<String> = actions
            .iter()
            .map(|action| {
                format!(
                    "- {} {}: {}",
                    action.tool,
                    action.target,
                    action.state.as_str()
                )
            })
            .collect();
        parts.push(format!(
            "Actions, as Lumen recorded them:\n{}",
            list.join("\n")
        ));
    }
    parts.push("This text was not checked against sources.".to_owned());
    parts.join("\n\n")
}
