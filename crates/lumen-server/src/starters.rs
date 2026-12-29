use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock};

use futures::StreamExt;
use lumen_core::events::{AnswerStatus, QueryEvent};
use lumen_core::types::{Collection, LlmPolicy};
use lumen_core::{Error, Result};
use lumen_llm::{ChatRequest, Message};
use lumen_store::{
    DEFAULT_PROJECT, LOCAL_WORKSPACE, MadeBy, NewOutput, NewVersion, Output, OutputCheck,
    OutputKind, Project,
};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::access::Caller;
use crate::answer::AnswerRequest;
use crate::engine::Engine;
use crate::output_text::{checklist_items, table_rows};
use crate::retrieve::{MAX_QUERY_CHARS, RetrieveRequest};

const MAX_FIELD_CHARS: usize = 4000;
const MAX_FILES: usize = 10;
const MAX_PASSAGES: usize = 12;
const READ_CHARS: usize = 24_000;
const TITLE_CHARS: usize = 100;
const REVISE_TOKENS: u32 = 8000;

static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]*\[(S\d+)\]").expect("valid pattern"));
static THINKING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)^\s*<think>.*?</think>").expect("valid pattern"));
static FENCED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)^```(?:markdown|md)?[ \t]*\n(.*)\n```$").expect("valid pattern")
});
static PLACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([^{}]*)\}").expect("valid pattern"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Answer,
    Write,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileUse {
    Required,
    Optional,
    Several,
    Links,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StarterField {
    pub name: String,
    pub label: String,
    #[serde(default)]
    pub example: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub long: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Starter {
    pub id: String,
    #[serde(skip_serializing)]
    order: u32,
    pub title: String,
    pub summary: String,
    #[serde(skip_serializing)]
    way: Way,
    pub kind: OutputKind,
    pub files: FileUse,
    #[serde(default = "default_tokens", skip_serializing)]
    max_tokens: u32,
    pub fields: Vec<StarterField>,
    #[serde(skip_serializing)]
    result: String,
    #[serde(default, skip_serializing)]
    instructions: String,
}

fn default_tokens() -> u32 {
    1024
}

#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
pub struct StarterRun {
    pub project_id: Option<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
    #[serde(default)]
    pub document_ids: Vec<String>,
}

pub struct Made {
    pub output: Output,
    pub notes: Vec<String>,
}

struct Passage {
    name: String,
    text: String,
}

struct Material {
    policy: LlmPolicy,
    passages: Vec<Passage>,
    notes: Vec<String>,
}

struct Draft {
    kind: OutputKind,
    content: String,
    checked: OutputCheck,
    policy: LlmPolicy,
    notes: Vec<String>,
}

fn places(pattern: &str) -> impl Iterator<Item = &str> {
    PLACE
        .captures_iter(pattern)
        .filter_map(|found| found.get(1).map(|name| name.as_str()))
}

impl Starter {
    fn check(&self, file: &str) -> std::result::Result<(), String> {
        if self.id != file {
            return Err(format!("the id '{}' is not the name of the file", self.id));
        }
        for (what, text) in [
            ("title", &self.title),
            ("summary", &self.summary),
            ("result", &self.result),
        ] {
            if text.trim().is_empty() {
                return Err(format!("{what} is empty"));
            }
        }
        let mut names = HashSet::new();
        for field in &self.fields {
            if field.name.is_empty() || field.label.trim().is_empty() {
                return Err("a field has no name or no label".into());
            }
            if !names.insert(field.name.as_str()) {
                return Err(format!("the field '{}' is there twice", field.name));
            }
        }
        if !self.fields.iter().any(|f| f.required) {
            return Err("no field is required".into());
        }
        for name in places(&self.result) {
            if !self.fields.iter().any(|f| f.required && f.name == name) {
                return Err(format!("result names '{name}', which is no required field"));
            }
        }
        match self.way {
            Way::Answer if self.files != FileUse::Required || self.kind != OutputKind::Document => {
                Err("an answer needs files and is a document".into())
            }
            Way::Write if self.instructions.trim().is_empty() => {
                Err("instructions are empty".into())
            }
            Way::Write if !(256..=8192).contains(&self.max_tokens) => {
                Err("max_tokens is not between 256 and 8192".into())
            }
            _ => Ok(()),
        }
    }

    fn filled(&self, run: &StarterRun) -> Result<Vec<(&StarterField, String)>> {
        if let Some(name) = run
            .fields
            .keys()
            .find(|name| !self.fields.iter().any(|f| &f.name == *name))
        {
            return Err(Error::Invalid(format!("there is no field '{name}'")));
        }
        let mut filled = Vec::new();
        for field in &self.fields {
            let value = run.fields.get(&field.name).map_or("", |v| v.trim());
            if value.is_empty() && field.required {
                return Err(Error::Invalid(format!("'{}' is empty", field.label)));
            }
            if value.chars().count() > MAX_FIELD_CHARS {
                return Err(Error::Invalid(format!(
                    "'{}' is longer than {MAX_FIELD_CHARS} characters",
                    field.label
                )));
            }
            if !value.is_empty() {
                filled.push((field, value.to_owned()));
            }
        }
        Ok(filled)
    }

    fn named(&self, filled: &[(&StarterField, String)]) -> String {
        let title = PLACE.replace_all(&self.result, |found: &Captures| {
            filled
                .iter()
                .find(|(field, _)| field.name == found[1])
                .map_or("", |(_, value)| value.as_str())
                .to_owned()
        });
        let line = title.split_whitespace().collect::<Vec<_>>().join(" ");
        match line.chars().count() > TITLE_CHARS {
            true => format!("{}…", first_chars(&line, TITLE_CHARS - 1).trim_end()),
            false => line,
        }
    }
}

pub fn load_starters(configs_dir: &Path) -> Result<Vec<Starter>> {
    let mut starters = Vec::new();
    let Ok(entries) = std::fs::read_dir(configs_dir.join("starters")) else {
        return Ok(starters);
    };
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_none_or(|ending| ending != "yaml") {
            continue;
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let broken = |why: String| Error::Config(format!("starters/{name}.yaml: {why}"));
        let starter: Starter = serde_yaml_ng::from_str(&std::fs::read_to_string(&path)?)
            .map_err(|e| broken(e.to_string()))?;
        starter.check(&name).map_err(broken)?;
        starters.push(starter);
    }
    starters.sort_by(|a, b| (a.order, &a.id).cmp(&(b.order, &b.id)));
    Ok(starters)
}

fn first_chars(text: &str, count: usize) -> &str {
    text.char_indices()
        .nth(count)
        .map_or(text, |(at, _)| &text[..at])
}

fn shown_name(uri: &str) -> String {
    uri.strip_prefix("upload/").unwrap_or(uri).to_owned()
}

fn enclosed(name: &str, text: &str) -> String {
    let end = format!("</{name}>");
    format!("<{name}>\n{}\n{end}", text.trim().replace(&end, ""))
}

fn cleaned(reply: &str) -> String {
    let text = THINKING.replace(reply, "");
    let text = text.trim();
    FENCED
        .captures(text)
        .map_or(text, |found| found.get(1).map_or(text, |m| m.as_str()))
        .trim()
        .to_owned()
}

fn shape(kind: OutputKind) -> &'static str {
    match kind {
        OutputKind::Document => "Format: Markdown text.",
        OutputKind::Table => {
            "Format: one Markdown table and nothing else. Every row has the same number of cells."
        }
        OutputKind::Checklist => {
            "Format: a Markdown checklist and nothing else. Each step is one line that starts with `- [ ] `. A heading starts with `## `."
        }
        OutputKind::Code => "Format: the code only.",
    }
}

fn misfit(kind: OutputKind, text: &str) -> Option<&'static str> {
    if text.is_empty() {
        return Some("it was empty");
    }
    match kind {
        OutputKind::Table => {
            let rows = table_rows(text);
            let width = rows.first().map_or(0, Vec::len);
            let even = rows.len() > 1 && width > 1 && rows.iter().all(|row| row.len() == width);
            (!even).then_some("it was not a table with rows of the same length")
        }
        OutputKind::Checklist => checklist_items(text)
            .is_empty()
            .then_some("it was not a checklist"),
        OutputKind::Document => (text.starts_with('{') || text.starts_with("[{"))
            .then_some("it was data for a program, not text"),
        OutputKind::Code => None,
    }
}

fn with_sources(text: &str, passages: &[Passage], notes: &mut Vec<String>) -> String {
    let mut used = Vec::new();
    let mut invented = false;
    let text = TAG.replace_all(text, |found: &Captures| {
        let known = found[1][1..]
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=passages.len()).contains(n));
        match known {
            Some(n) => {
                if !used.contains(&n) {
                    used.push(n);
                }
                found[0].to_owned()
            }
            None => {
                invented = true;
                String::new()
            }
        }
    });
    if invented {
        notes.push(
            "The AI model named a source that does not exist. The name was taken out.".into(),
        );
    }
    if used.is_empty() {
        if !passages.is_empty() {
            notes.push("The AI model did not say which parts come from your files.".into());
        }
        return text.into_owned();
    }
    used.sort_unstable();
    let list: Vec<String> = used
        .iter()
        .map(|n| format!("- S{n}: {}", passages[n - 1].name))
        .collect();
    format!("{text}\n\n## Sources\n\n{}", list.join("\n"))
}

impl Engine {
    pub fn starter(&self, id: &str) -> Result<Starter> {
        load_starters(&self.config.configs_dir)?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| Error::NotFound(format!("starter '{id}'")))
    }

    pub async fn run_starter(
        self: &Arc<Self>,
        caller: &Caller,
        starter: &Starter,
        run: &StarterRun,
    ) -> Result<Made> {
        let project =
            self.writable_project(caller, run.project_id.as_deref().unwrap_or(DEFAULT_PROJECT))?;
        let filled = starter.filled(run)?;
        let title = starter.named(&filled);
        let draft = match starter.way {
            Way::Answer => self.answered(caller, &project, &filled).await?,
            Way::Write => {
                self.written(caller, starter, &project, &filled, run)
                    .await?
            }
        };
        let new = NewOutput {
            project_id: project.id,
            conversation_id: None,
            kind: draft.kind,
            title,
            first: NewVersion {
                content: draft.content,
                made_by: MadeBy::Model,
                checked: draft.checked,
                llm_policy: Some(draft.policy),
                ..NewVersion::default()
            },
        };
        Ok(Made {
            output: self
                .store
                .create_output(LOCAL_WORKSPACE, &new, &caller.principal())?,
            notes: draft.notes,
        })
    }

    fn readable_files(&self, caller: &Caller, project: &Project) -> Result<Vec<Collection>> {
        Ok(self
            .store
            .project_collections(LOCAL_WORKSPACE, &project.id)?
            .into_iter()
            .map(|linked| linked.collection)
            .filter(|c| caller.can_read(c) && c.default_index_id.is_some())
            .collect())
    }

    async fn answered(
        self: &Arc<Self>,
        caller: &Caller,
        project: &Project,
        filled: &[(&StarterField, String)],
    ) -> Result<Draft> {
        let mut collections = self.readable_files(caller, project)?;
        if collections.is_empty() {
            return Err(Error::Invalid("this project has no files yet".into()));
        }
        collections.retain(|c| project.llm_policy.strictest(c.llm_policy) == c.llm_policy);
        if collections.is_empty() {
            return Err(Error::Policy(
                "the project is stricter about AI models than its files, so Lumen cannot answer from them. Change this under Privacy on the page of the project, or in Settings for the files".into(),
            ));
        }
        let query = searched(filled);
        for collection in collections {
            let request = AnswerRequest {
                retrieve: RetrieveRequest {
                    collection: collection.id.clone(),
                    query: query.clone(),
                    ..RetrieveRequest::default()
                },
                ..AnswerRequest::default()
            };
            self.require_model(&collection, &request).await?;
            let mut events = self.answer_as(request, "starter", Some(caller.principal()));
            let mut names: Vec<(String, String)> = Vec::new();
            let mut answer = None;
            while let Some(event) = events.recv().await {
                match event {
                    QueryEvent::Retrieval { hits, sources, .. } => {
                        names = sources
                            .into_iter()
                            .map(|s| {
                                let hit =
                                    hits.iter().find(|h| h.chunk.document_id == s.document_id);
                                (
                                    s.tag,
                                    hit.map_or(s.document_id, |h| shown_name(&h.document_uri)),
                                )
                            })
                            .collect();
                    }
                    QueryEvent::Error { message } => return Err(Error::Upstream(message)),
                    QueryEvent::Done {
                        status,
                        answer: draft,
                        verified_answer,
                        ..
                    } => {
                        answer = match status {
                            AnswerStatus::Verified => {
                                verified_answer.map(|text| (text, OutputCheck::Checked))
                            }
                            AnswerStatus::Provisional => {
                                Some((verified_answer.unwrap_or(draft), OutputCheck::NotChecked))
                            }
                            AnswerStatus::Abstained | AnswerStatus::Failed => None,
                        };
                    }
                    _ => {}
                }
            }
            let Some((text, checked)) = answer.filter(|(text, _)| !text.trim().is_empty()) else {
                continue;
            };
            let list: Vec<String> = names
                .iter()
                .filter(|(tag, _)| text.contains(&format!("[{tag}]")))
                .map(|(tag, name)| format!("- {tag}: {name}"))
                .collect();
            let content = match list.is_empty() {
                true => text,
                false => format!("{}\n\n## Sources\n\n{}", text.trim(), list.join("\n")),
            };
            return Ok(Draft {
                kind: OutputKind::Document,
                content,
                checked,
                policy: collection.llm_policy,
                notes: Vec::new(),
            });
        }
        Err(Error::NotFound(
            "Lumen found no answer to this in your files. Ask in other words, or add the file that has the answer".into(),
        ))
    }

    async fn written(
        self: &Arc<Self>,
        caller: &Caller,
        starter: &Starter,
        project: &Project,
        filled: &[(&StarterField, String)],
        run: &StarterRun,
    ) -> Result<Draft> {
        let least = match starter.files {
            FileUse::Several => 2,
            FileUse::Links => 1,
            FileUse::Required | FileUse::Optional => 0,
        };
        let mut chosen: Vec<&String> = Vec::new();
        for id in &run.document_ids {
            if !chosen.contains(&id) {
                chosen.push(id);
            }
        }
        if chosen.len() < least {
            return Err(Error::Invalid(match starter.files {
                FileUse::Links => "add at least one web page".into(),
                _ => format!("choose at least {least} files"),
            }));
        }
        if chosen.len() > MAX_FILES {
            return Err(Error::Invalid(format!("choose at most {MAX_FILES} files")));
        }
        let collections = self.readable_files(caller, project)?;
        let material = match chosen.is_empty() {
            true => self.found(project, collections, &searched(filled)).await?,
            false => self.chosen(project, &collections, &chosen)?,
        };
        if starter.files == FileUse::Required && material.passages.is_empty() {
            return Err(Error::Invalid("this project has no files yet".into()));
        }
        let mut user = String::new();
        if !material.passages.is_empty() {
            let sources: Vec<String> = material
                .passages
                .iter()
                .enumerate()
                .map(|(i, p)| format!("[S{}] ({})\n{}", i + 1, p.name, p.text.trim()))
                .collect();
            user = format!("{}\n\n", enclosed("sources", &sources.join("\n\n")));
        }
        let request: Vec<String> = filled
            .iter()
            .map(|(field, value)| format!("{} {value}", field.label))
            .collect();
        user.push_str(&enclosed("request", &request.join("\n")));
        let system = format!(
            "{}\n\n{}\n{}",
            self.config.prompt("starter").trim(),
            starter.instructions.trim(),
            shape(starter.kind)
        );
        let (text, problem) = self
            .generated(
                material.policy,
                &system,
                &user,
                starter.max_tokens,
                starter.kind,
            )
            .await?;
        let mut notes = material.notes;
        let mut kind = starter.kind;
        if let Some(why) = problem {
            if misfit(OutputKind::Document, &text).is_some() {
                return Err(Error::Upstream(format!(
                    "the reply of the AI model could not be used, because {why}"
                )));
            }
            kind = OutputKind::Document;
            notes.push(format!(
                "The AI model did not write a {}, so its reply was kept as plain text.",
                starter.kind.as_str()
            ));
        }
        Ok(Draft {
            kind,
            content: with_sources(&text, &material.passages, &mut notes),
            checked: OutputCheck::NotChecked,
            policy: material.policy,
            notes,
        })
    }

    fn chosen(
        &self,
        project: &Project,
        collections: &[Collection],
        ids: &[&String],
    ) -> Result<Material> {
        let share = READ_CHARS / ids.len();
        let mut material = Material {
            policy: project.llm_policy,
            passages: Vec::new(),
            notes: Vec::new(),
        };
        for id in ids {
            let missing = || {
                Error::NotFound(
                    "One of the chosen files is no longer in this project. Choose the files again"
                        .into(),
                )
            };
            let document = self.store.document(id)?.ok_or_else(missing)?;
            let collection = collections
                .iter()
                .find(|c| c.id == document.collection_id)
                .ok_or_else(missing)?;
            let text = self.store.document_text(id)?.ok_or_else(missing)?;
            let part = first_chars(&text, share);
            if part.len() < text.len() {
                material.notes.push(format!(
                    "Only the beginning of {} was read, because it is long.",
                    shown_name(&document.uri)
                ));
            }
            material.policy = material.policy.strictest(collection.llm_policy);
            material.passages.push(Passage {
                name: shown_name(&document.uri),
                text: part.to_owned(),
            });
        }
        Ok(material)
    }

    async fn found(
        self: &Arc<Self>,
        project: &Project,
        mut collections: Vec<Collection>,
        query: &str,
    ) -> Result<Material> {
        let before = collections.len();
        collections.retain(|c| self.llm.generation_allowed(c.llm_policy));
        let mut material = Material {
            policy: project.llm_policy,
            passages: Vec::new(),
            notes: Vec::new(),
        };
        if collections.len() < before {
            material
                .notes
                .push("Some files were left out, because no AI model may read them.".into());
        }
        let each = MAX_PASSAGES / collections.len().clamp(1, MAX_PASSAGES);
        for collection in &collections {
            let request = RetrieveRequest {
                collection: collection.id.clone(),
                query: query.to_owned(),
                ..RetrieveRequest::default()
            };
            let retrieval = self.retrieve(&request).await?;
            for source in retrieval.sources.into_iter().take(each) {
                let name = retrieval
                    .hits
                    .iter()
                    .find(|h| h.chunk.document_id == source.document_id)
                    .map_or(source.document_id, |h| shown_name(&h.document_uri));
                material.passages.push(Passage {
                    name,
                    text: source.text,
                });
                material.policy = material.policy.strictest(collection.llm_policy);
            }
            if material.passages.len() >= MAX_PASSAGES {
                break;
            }
        }
        Ok(material)
    }

    async fn generated(
        &self,
        policy: LlmPolicy,
        system: &str,
        user: &str,
        max_tokens: u32,
        kind: OutputKind,
    ) -> Result<(String, Option<&'static str>)> {
        if !self.llm.generation_allowed(policy) {
            return Err(Error::Policy(
                "no AI model may read this project or its files, so nothing can be written. Change this under Privacy on the page of the project, or in Settings for the files".into(),
            ));
        }
        let generation = &self.config.pipeline.generation;
        self.llm.require_connected(&generation.provider).await?;
        let mut kept = String::new();
        let mut problem = None;
        for _ in 0..2 {
            let again = problem.map_or_else(String::new, |why| {
                format!(
                    "\n\nYour last reply could not be used, because {why}. {}",
                    shape(kind)
                )
            });
            let request = ChatRequest {
                messages: vec![
                    Message::system(system),
                    Message::user(format!("{user}{again}")),
                ],
                model: generation.model.clone(),
                max_tokens,
                temperature: generation.temperature,
            };
            let mut stream = self
                .llm
                .stream(&generation.provider, policy, request)
                .await?;
            let mut reply = String::new();
            while let Some(piece) = stream.tokens.next().await {
                reply.push_str(&piece?);
            }
            let text = cleaned(&reply);
            problem = misfit(kind, &text);
            if !text.is_empty() {
                kept = text;
            }
            if problem.is_none() {
                break;
            }
        }
        match kept.is_empty() {
            true => Err(Error::Upstream(
                "the AI model sent no text. Try again, or say more exactly what you want".into(),
            )),
            false => Ok((kept, problem)),
        }
    }

    fn rule_of(&self, output: &str, version: &str) -> Result<LlmPolicy> {
        Ok(self
            .store
            .output_versions(LOCAL_WORKSPACE, output)?
            .into_iter()
            .find(|v| v.id == version)
            .map_or(LlmPolicy::NoLlm, |v| v.llm_policy))
    }

    pub async fn revise_output(
        &self,
        caller: &Caller,
        id: &str,
        after: &str,
        request: &str,
    ) -> Result<Output> {
        let output = self.writable_output(caller, id)?;
        let request = request.trim();
        if request.is_empty() || request.chars().count() > MAX_FIELD_CHARS {
            return Err(Error::Invalid(format!(
                "the change must be 1 to {MAX_FIELD_CHARS} characters"
            )));
        }
        if output.current_version_id != after {
            return Err(Error::Conflict(
                "a newer version was added in the meantime".into(),
            ));
        }
        let text = self
            .store
            .output_text(LOCAL_WORKSPACE, id, after)?
            .unwrap_or_default();
        if text.chars().count() > READ_CHARS {
            return Err(Error::Invalid(
                "this text is too long for the AI model to change in one go. Edit it yourself, or ask for a shorter result first".into(),
            ));
        }
        let project = self.readable_project(caller, &output.project_id)?;
        let linked = self
            .store
            .project_collections(LOCAL_WORKSPACE, &project.id)?;
        let around = linked.iter().fold(project.llm_policy, |policy, l| {
            policy.strictest(l.collection.llm_policy)
        });
        let _ = self.rule_of(id, after)?;
        let policy = around;
        let system = format!(
            "{}\n{}",
            self.config.prompt("revise").trim(),
            shape(output.kind)
        );
        let user = format!(
            "{}\n\n{}",
            enclosed("text", &text),
            enclosed("request", request)
        );
        let (content, problem) = self
            .generated(policy, &system, &user, REVISE_TOKENS, output.kind)
            .await
            .map_err(|refused| match refused {
                Error::Policy(_) if policy != around => Error::Policy(
                    "the files this text was made from do not let this AI model read it. Edit the text yourself, or use an AI model on this computer if the files allow that".into(),
                ),
                other => other,
            })?;
        if let Some(why) = problem {
            return Err(Error::Upstream(format!(
                "the reply of the AI model could not be used, because {why}. Your text was not changed"
            )));
        }
        if content == text.trim() {
            return Err(Error::Upstream(
                "the AI model changed nothing. Try again, or say more exactly what you want".into(),
            ));
        }
        let new = NewVersion {
            content,
            made_by: MadeBy::Model,
            checked: OutputCheck::NotChecked,
            llm_policy: Some(policy),
            after: Some(after.to_owned()),
            ..NewVersion::default()
        };
        self.store
            .add_output_version(LOCAL_WORKSPACE, id, &new, &caller.principal())
    }
}

fn searched(filled: &[(&StarterField, String)]) -> String {
    let words: Vec<&str> = filled.iter().map(|(_, value)| value.as_str()).collect();
    first_chars(&words.join("\n"), MAX_QUERY_CHARS).to_owned()
}
