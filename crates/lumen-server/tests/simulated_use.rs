use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lumen_core::config::PipelineConfig;
use lumen_core::events::StageTimings;
use lumen_core::now_ms;
use lumen_core::types::{Collection, DocKind, LlmPolicy, SourceDoc};
use lumen_server::config::{ConsolidationConfig, DEFAULT_CONTROL_SHARE};
use lumen_server::rerank::Observe;
use lumen_server::retrieve::{Retrieval, RetrieveRequest};
use lumen_server::review::grade;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    ClaimDraft, ClaimEvidence, ClaimRecord, Judgement, LOCAL_WORKSPACE, Label, LabelSettings,
    LabelStream, LabelType, LearnSettings, MessageRole, MessageStatus, NewArtefact, NewMessage,
    NewProject, NewProjectCollection, NewPromotion, Part, PromotionAction, RERANKER, ReviewItemRow,
    ReviewMode, Sampling, TraceRecord, project_scope, scope_of, unit,
};
use serde_json::{Value, json};

const FEATURES: [&str; 7] = [
    "dense", "bm25", "rank", "cross", "support", "age", "affinity",
];
const WEEK_MS: i64 = 7 * 86_400_000;
const DAY_MS: i64 = 86_400_000;
const WEEKS: usize = 26;
const TOPICS: usize = 8;
const ASKED_PER_WEEK: usize = 5;
const REVIEWERS: usize = 4;
const REHEARSAL: u64 = 99;
const FIRST_AGE: i64 = 60;
const SECOND_AGE: i64 = 26;
const USER: &str = "erin";

const NAMES: [[&str; TOPICS]; 4] = [
    [
        "Balorin", "Cestova", "Dumarel", "Ferrixo", "Golvane", "Hestrum", "Ivarode", "Jelquin",
    ],
    [
        "Kormeda", "Lustrin", "Mavexil", "Norvalt", "Ospirane", "Pelgora", "Quintave", "Rosmund",
    ],
    [
        "Sarvelo", "Tolmera", "Ulvandi", "Vestigo", "Wendrial", "Xanthor", "Yorbane", "Zelmira",
    ],
    [
        "Ambrosk", "Brivane", "Corlune", "Drostel", "Elvarum", "Fandrel", "Grimsol", "Halvero",
    ],
];

#[derive(Clone, Copy, PartialEq)]
enum Folder {
    Prices,
    Plans,
    Handbook,
    Minutes,
}

const FOLDERS: [Folder; 4] = [
    Folder::Prices,
    Folder::Plans,
    Folder::Handbook,
    Folder::Minutes,
];

impl Folder {
    fn index(self) -> usize {
        self as usize
    }

    fn name(self) -> &'static str {
        ["prices", "plans", "handbook", "minutes"][self.index()]
    }

    fn new_topics(self, week: usize) -> usize {
        match self {
            Self::Prices => 2,
            Self::Plans if week.is_multiple_of(4) => 4,
            Self::Minutes if week.is_multiple_of(2) => 2,
            _ => 0,
        }
    }

    fn passage(self, topic: usize, version: usize) -> String {
        let name = NAMES[self.index()][topic];
        let value = 110 + 17 * topic + 23 * version;
        match self {
            Self::Prices => format!("The price of {name} is {value} euros for one box."),
            Self::Plans => format!("The plan for {name} is to deliver {value} units to the shop."),
            Self::Handbook if version == 0 => {
                format!("The rule for {name} is to ask {value} people before it is used.")
            }
            Self::Handbook => format!("The team talked about {name} and the rule for it at lunch."),
            Self::Minutes => format!("The meeting decided that {name} gets room {value}."),
        }
    }

    fn question(self, topic: usize, wording: usize) -> String {
        let name = NAMES[self.index()][topic];
        let words = match self {
            Self::Prices => [
                "What is the price of {}?",
                "How many euros is one box of {}?",
                "Tell me the price of {}.",
                "What does {} cost?",
            ],
            Self::Plans => [
                "What is the plan for {}?",
                "How many units of {} do we deliver?",
                "Tell me the plan for {}.",
                "What do we deliver to the shop for {}?",
            ],
            Self::Handbook => [
                "What is the rule for {}?",
                "How many people do I ask about {}?",
                "Tell me the rule for {}.",
                "What do I do before {} is used?",
            ],
            Self::Minutes => [
                "What did the meeting decide about {}?",
                "Which room does {} get?",
                "Tell me the room of {}.",
                "Where does {} go?",
            ],
        };
        words[wording].replace("{}", name)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum People {
    User,
    WrongCorrections,
    RepeatedText,
}

impl People {
    fn name(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::WrongCorrections => "wrong_corrections",
            Self::RepeatedText => "repeated_text",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Setting {
    Shipped,
    WhatIf,
}

impl Setting {
    fn name(self) -> &'static str {
        match self {
            Self::Shipped => "shipped",
            Self::WhatIf => "what_if",
        }
    }

    fn sampling(self) -> Sampling {
        match self {
            Self::Shipped => Sampling::default(),
            Self::WhatIf => Sampling {
                audit_p: 1.0,
                ..Sampling::default()
            },
        }
    }

    fn learning(self) -> LearnSettings {
        match self {
            Self::Shipped => LearnSettings::default(),
            Self::WhatIf => LearnSettings {
                noise: 0.0,
                miss_upper: Some(0.0),
                ..LearnSettings::default()
            },
        }
    }
}

struct File {
    topic: usize,
    document: String,
}

struct Shelf {
    collection: Collection,
    files: Vec<File>,
}

impl Shelf {
    fn of_topic(&self, topic: usize) -> Vec<&str> {
        self.files
            .iter()
            .filter(|f| f.topic == topic)
            .map(|f| f.document.as_str())
            .collect()
    }

    fn right(&self, folder: Folder, topic: usize) -> &str {
        let files = self.of_topic(topic);
        match folder {
            Folder::Handbook => files[0],
            Folder::Minutes if topic % 2 == 1 => files[0],
            _ => files[files.len() - 1],
        }
    }
}

struct Asked {
    week: usize,
    folder: Folder,
    topic: usize,
    on: Option<usize>,
    off: Option<usize>,
}

struct World {
    engine: Arc<Engine>,
    project: String,
    conversation: String,
    shelves: Vec<Shelf>,
    reviewers: Vec<String>,
    user: String,
    seed: u64,
    setting: Setting,
    people: People,
    weeks: usize,
    asked: Vec<Asked>,
    drawn: usize,
    candidates: usize,
    refused: BTreeMap<String, usize>,
    first_promoted: Option<usize>,
    _dir: tempfile::TempDir,
}

fn engine_at(dir: &Path, sampling: Sampling) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: Vec::new(),
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 60_000,
        latency_budget_ms: 20_000,
        no_llm: true,
        verify_open: false,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling,
        capture_verify: true,
        retention_days: 90,
        review: Default::default(),
        consolidation: ConsolidationConfig {
            project_ranking: true,
            ..Default::default()
        },
    })
    .unwrap()
}

fn place(retrieval: &Retrieval, document: &str) -> Option<usize> {
    retrieval
        .sources
        .iter()
        .position(|s| s.document_id == document)
}

fn reciprocal(position: Option<usize>) -> f64 {
    position.map_or(0.0, |p| 1.0 / (p + 1) as f64)
}

fn served(retrieval: &Retrieval) -> Vec<(String, usize, usize)> {
    retrieval
        .sources
        .iter()
        .map(|s| (s.document_id.clone(), s.start, s.end))
        .collect()
}

impl World {
    async fn new(seed: u64, setting: Setting, people: People, weeks: usize) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let engine = engine_at(dir.path(), setting.sampling());
        let store = &engine.store;
        let project = store
            .create_project(
                LOCAL_WORKSPACE,
                &NewProject {
                    name: "shop".into(),
                    ..Default::default()
                },
                USER,
            )
            .unwrap()
            .id;
        let conversation = store
            .create_conversation(LOCAL_WORKSPACE, &project, "questions", USER)
            .unwrap()
            .id;
        let shelves = FOLDERS
            .iter()
            .map(|folder| Shelf {
                collection: store
                    .create_project_collection(
                        LOCAL_WORKSPACE,
                        &project,
                        &NewProjectCollection {
                            display_name: folder.name().into(),
                            llm_policy: LlmPolicy::LocalOnly,
                            read_groups: Vec::new(),
                        },
                    )
                    .unwrap()
                    .collection,
                files: Vec::new(),
            })
            .collect();
        let labeller = |name: &str| store.labeller_for_principal(name).unwrap().id;
        let reviewers = (0..REVIEWERS)
            .map(|n| labeller(&format!("reviewer-{n}")))
            .collect();
        let user = labeller(USER);
        let mut world = Self {
            engine,
            project,
            conversation,
            shelves,
            reviewers,
            user,
            seed,
            setting,
            people,
            weeks,
            asked: Vec::new(),
            drawn: 0,
            candidates: 0,
            refused: BTreeMap::new(),
            first_promoted: None,
            _dir: dir,
        };
        for folder in FOLDERS {
            let topics: Vec<usize> = (0..TOPICS).collect();
            let second = match folder {
                Folder::Handbook => FIRST_AGE,
                _ => SECOND_AGE,
            };
            world.add_files(folder, &topics, FIRST_AGE).await;
            world.add_files(folder, &topics, second).await;
        }
        world
    }

    fn sql(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.engine.config.db_path()).unwrap()
    }

    fn scope(&self) -> String {
        project_scope(&self.project)
    }

    fn draw(&self, what: &str, parts: &[usize]) -> f64 {
        let words: Vec<String> = std::iter::once(self.seed.to_string())
            .chain(parts.iter().map(usize::to_string))
            .collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        unit(what, &words)
    }

    fn pick(&self, what: &str, parts: &[usize], among: usize) -> usize {
        ((self.draw(what, parts) * among as f64) as usize).min(among - 1)
    }

    async fn add_files(&mut self, folder: Folder, topics: &[usize], weeks_old: i64) {
        let shelf = &self.shelves[folder.index()];
        let docs: Vec<(usize, SourceDoc)> = topics
            .iter()
            .map(|&topic| {
                let version = shelf.of_topic(topic).len();
                let title = format!("{}-{version}", NAMES[folder.index()][topic].to_lowercase());
                (
                    topic,
                    SourceDoc {
                        uri: format!("{title}.md"),
                        title,
                        kind: DocKind::Markdown,
                        language: None,
                        text: folder.passage(topic, version),
                    },
                )
            })
            .collect();
        let pipeline = self.engine.pipeline(None).unwrap();
        let batch: Vec<SourceDoc> = docs.iter().map(|(_, d)| d.clone()).collect();
        self.engine
            .ingest(&shelf.collection, batch.into(), &pipeline, |_, _| {})
            .await
            .unwrap();
        let collection = shelf.collection.id.clone();
        let written = now_ms() - weeks_old * WEEK_MS;
        let db = self.sql();
        for (topic, doc) in docs {
            let document = self
                .engine
                .store
                .source_document(&collection, &doc.uri)
                .unwrap()
                .unwrap();
            for change in [
                "UPDATE documents SET updated_at = ?2 WHERE id = ?1",
                "UPDATE document_revisions SET created_at = ?2 WHERE document_id = ?1",
            ] {
                db.execute(change, rusqlite::params![document, written])
                    .unwrap();
            }
            self.shelves[folder.index()]
                .files
                .push(File { topic, document });
        }
    }

    async fn new_files(&mut self, week: usize) {
        for folder in FOLDERS {
            let mut left: Vec<usize> = (0..TOPICS).collect();
            let topics: Vec<usize> = (0..folder.new_topics(week))
                .map(|n| {
                    let at = self.pick("new_file", &[week, folder.index(), n], left.len());
                    left.remove(at)
                })
                .collect();
            if !topics.is_empty() {
                self.add_files(folder, &topics, 0).await;
            }
        }
    }

    async fn search(&self, folder: Folder, query: &str, learned: Option<&str>) -> Retrieval {
        let observe = learned.map(|seed| Observe {
            seed: seed.into(),
            explore: false,
        });
        self.engine
            .retrieve_observed(
                &RetrieveRequest {
                    collection: self.shelves[folder.index()].collection.id.clone(),
                    query: query.into(),
                    project: learned.map(|_| self.project.clone()),
                    ..Default::default()
                },
                observe.as_ref(),
            )
            .await
            .unwrap()
    }

    fn question(&self, week: usize, folder: Folder, n: usize) -> (Folder, usize, usize) {
        if self.people == People::RepeatedText {
            return (
                Folder::Handbook,
                self.pick("repeated_topic", &[week], TOPICS),
                self.pick("repeated_wording", &[week], 4),
            );
        }
        let at = [week, folder.index(), n];
        (
            folder,
            self.pick("topic", &at, TOPICS),
            self.pick("wording", &at, 4),
        )
    }

    async fn ask(&mut self, week: usize, slot: Folder, n: usize) {
        let at = [week, slot.index(), n];
        let (folder, topic, wording) = self.question(week, slot, n);
        let query = folder.question(topic, wording);
        let trace = format!("s{}-w{week}-{}-{n}", self.seed, slot.name());
        let on = self.search(folder, &query, Some(&trace)).await;
        let off = self.search(folder, &query, None).await;
        let shelf = &self.shelves[folder.index()];
        let right = shelf.right(folder, topic).to_string();
        let same_topic: Vec<String> = shelf.of_topic(topic).into_iter().map(Into::into).collect();
        let found = place(&on, &right);
        let quoted = match self.people {
            People::RepeatedText => place(&on, &same_topic[1]),
            _ => found.filter(|_| self.draw("quote", &at) < 0.7),
        }
        .unwrap_or(0);
        let record = self.answer(&trace, &query, &on, quoted);
        if record.audit_drawn() {
            self.drawn += 1;
            self.review(&record.id, &at);
        }
        match self.people {
            People::User => {
                let wrong = on.sources[quoted].document_id != right;
                if wrong && self.draw("correct", &at) < 0.3 {
                    self.correct(&record.id, &on, found);
                }
            }
            People::WrongCorrections => {
                let others: Vec<usize> = (0..on.sources.len())
                    .filter(|&i| {
                        let document = &on.sources[i].document_id;
                        *document != right && same_topic.contains(document)
                    })
                    .collect();
                let marked =
                    (!others.is_empty()).then(|| others[self.pick("mark", &at, others.len())]);
                self.correct(&record.id, &on, marked);
            }
            People::RepeatedText => self.judge(Judgement::new(
                &record.id,
                &self.user,
                Label::Supported,
                ReviewMode::Inline,
                LabelStream::Nominated,
                json!({}),
            )),
        }
        self.asked.push(Asked {
            week,
            folder,
            topic,
            on: found,
            off: place(&off, &right),
        });
    }

    fn answer(&self, id: &str, query: &str, on: &Retrieval, quoted: usize) -> ClaimRecord {
        let store = &self.engine.store;
        let source = &on.sources[quoted];
        let collection_id = Some(on.collection.id.clone());
        let created_at = now_ms();
        let message = store
            .add_message(
                LOCAL_WORKSPACE,
                &self.conversation,
                &NewMessage {
                    parent_id: None,
                    role: MessageRole::Assistant,
                    parts: vec![Part::text(&source.text)],
                    answer_kind: None,
                    connection_id: None,
                    model: None,
                    status: MessageStatus::Done,
                    imported: false,
                },
                USER,
            )
            .unwrap()
            .id;
        let trace = TraceRecord {
            id: id.into(),
            collection_id: collection_id.clone(),
            index_id: Some(on.index.id.clone()),
            kind: "answer".into(),
            origin: "test".into(),
            query: query.into(),
            answer: Some(source.text.clone()),
            abstained: false,
            confidence: None,
            coverage: None,
            top_score: None,
            generator: None,
            timings: StageTimings::default(),
            hits: on.hits.clone(),
            sources: on.sources.clone(),
            claims: Vec::new(),
            repairs: Vec::new(),
            abstain: None,
            status: None,
            shown_answer: None,
            completeness_note: None,
            created_at,
        };
        let record = ClaimRecord::new(
            ClaimDraft {
                trace_id: id.into(),
                collection_id,
                sentence_index: 0,
                claim_text: source.text.clone(),
                evidence: vec![ClaimEvidence::new(
                    source.document_id.clone(),
                    None,
                    source.start,
                    source.end,
                    &source.text,
                )],
                verdict: "supported".into(),
                score: 0.9,
                scores: json!({}),
                model_id: "m".into(),
                backend: "lexical".into(),
                probability: 0.9,
                disagreement: false,
                created_at,
            },
            &self.setting.sampling(),
        );
        store
            .insert_answer_trace(&trace, std::slice::from_ref(&record), &message)
            .unwrap();
        store.insert_exposures(id, &on.exposures).unwrap();
        record
    }

    fn judge(&self, judgement: Judgement) {
        self.engine.store.insert_judgement(&judgement).unwrap();
    }

    fn review(&self, claim: &str, at: &[usize; 3]) {
        let first = self.pick("reviewer", at, REVIEWERS);
        let second = (first + 1 + self.pick("second_reviewer", at, REVIEWERS - 1)) % REVIEWERS;
        for (turn, who) in [first, second].into_iter().enumerate() {
            let mut served = 0;
            while self.draw("control", &[at[0], at[1], at[2], turn, served]) < DEFAULT_CONTROL_SHARE
            {
                self.control(claim, who, &[at[0], at[1], at[2], turn, served]);
                served += 1;
            }
            let sees_it = self.draw("review", &[at[0], at[1], at[2], turn]) < 0.95;
            let label = if sees_it {
                Label::Supported
            } else {
                Label::Unsupported
            };
            self.judge(Judgement::new(
                claim,
                &self.reviewers[who],
                label,
                ReviewMode::Blind,
                LabelStream::Audit,
                json!({}),
            ));
        }
    }

    fn control(&self, claim: &str, who: usize, at: &[usize; 5]) {
        let store = &self.engine.store;
        let (truth, right, wrong) = if self.draw("control_truth", at) < 0.5 {
            ("supported", Label::Supported, Label::Unsupported)
        } else {
            ("unsupported", Label::Unsupported, Label::Supported)
        };
        let label = if self.draw("control_review", at) < 0.95 {
            right
        } else {
            wrong
        };
        let mut row = ReviewItemRow::new(
            &self.reviewers[who],
            claim,
            LabelStream::Control,
            Value::Null,
        );
        row.control_kind = Some("number".into());
        row.control_truth = Some(truth.into());
        row.difficulty_band = Some(store.claim(claim).unwrap().unwrap().band() as u8);
        assert!(store.insert_review_item(&row).unwrap());
        let mut judgement = Judgement::new(
            claim,
            &self.reviewers[who],
            label,
            ReviewMode::Blind,
            LabelStream::Control,
            Value::Null,
        );
        judgement.label_type = LabelType::Control;
        judgement.item_id = Some(row.id.clone());
        let outcome = grade(truth, label);
        assert!(
            store
                .answer_review_item(&row.id, &judgement, Some(outcome))
                .unwrap()
        );
    }

    fn correct(&self, claim: &str, on: &Retrieval, marked: Option<usize>) {
        let mut judgement = Judgement::new(
            claim,
            &self.user,
            Label::Unsupported,
            ReviewMode::Inline,
            LabelStream::Nominated,
            json!({}),
        );
        judgement.reason = Some("wrong_source".into());
        judgement.span = marked.map(|i| {
            let source = &on.sources[i];
            json!({ "source": source.tag, "start": 0, "end": source.end - source.start })
        });
        self.judge(judgement);
    }

    async fn learn(&self) -> Vec<Value> {
        self.engine
            .store
            .recompute_labels(&LabelSettings {
                enqueue: true,
                ..LabelSettings::default()
            })
            .unwrap();
        lumen_server::rerank::update(&self.engine, &self.setting.learning())
            .await
            .unwrap()
            .into_iter()
            .filter(|r| r["scope"] == json!(self.scope()))
            .map(|mut r| r["report"].take())
            .collect()
    }

    async fn week(&mut self, week: usize) {
        self.new_files(week).await;
        for n in 0..ASKED_PER_WEEK {
            for folder in FOLDERS {
                self.ask(week, folder, n).await;
            }
        }
        for report in self.learn().await {
            if report.get("train_pairs").is_some() {
                self.candidates += 1;
            }
            for gate in report["gates"].as_array().into_iter().flatten() {
                if gate["passed"] == json!(false) {
                    let name = gate["name"].as_str().unwrap_or("unnamed").to_string();
                    *self.refused.entry(name).or_default() += 1;
                }
            }
        }
        if self.first_promoted.is_none() && self.promoted() > 0 {
            self.first_promoted = Some(week);
        }
        self.a_week_passes();
    }

    fn promoted(&self) -> usize {
        self.engine
            .store
            .promotions(LOCAL_WORKSPACE, &self.project)
            .unwrap()
            .iter()
            .filter(|p| p.action == PromotionAction::Promoted)
            .count()
    }

    fn a_week_passes(&self) {
        let mut db = self.sql();
        let columns: Vec<(String, String)> = db
            .prepare(
                "SELECT m.name, p.name FROM sqlite_master m, pragma_table_info(m.name) p
                 WHERE m.type = 'table' AND m.sql NOT LIKE 'CREATE VIRTUAL%'
                 AND m.name NOT IN ('spans', 'verdict_events', 'fact_events')
                 AND (substr(p.name, -3) = '_at' OR substr(p.name, -6) = '_until')",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let tx = db.transaction().unwrap();
        for (table, column) in columns {
            tx.execute(
                &format!(
                    "UPDATE \"{table}\" SET \"{column}\" = \"{column}\" - ?1
                     WHERE typeof(\"{column}\") = 'integer' AND \"{column}\" > 0"
                ),
                [WEEK_MS],
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }

    async fn live(seed: u64, setting: Setting, people: People, weeks: usize) -> Self {
        let mut world = Self::new(seed, setting, people, weeks).await;
        for week in 1..=weeks {
            world.week(week).await;
        }
        world
    }

    fn checks(&self) -> BTreeMap<&'static str, bool> {
        let store = &self.engine.store;
        let found = self.asked.iter().filter(|a| a.off.is_some()).count();
        let first = self.asked.iter().filter(|a| a.off == Some(0)).count();
        let own_order = self
            .shelves
            .iter()
            .map(|s| scope_of(Some(&s.collection.id)))
            .chain([scope_of(None)])
            .any(|scope| store.champion_artefact(&scope, RERANKER).unwrap().is_some());
        let one = |sql: &str| -> i64 { self.sql().query_row(sql, [], |r| r.get(0)).unwrap() };
        let expected = self.weeks * ASKED_PER_WEEK * FOLDERS.len();
        let age = now_ms() - one("SELECT min(updated_at) FROM documents");
        let oldest = (FIRST_AGE + self.weeks as i64) * WEEK_MS;
        BTreeMap::from([
            (
                "C1",
                found * 100 >= self.asked.len() * 95 && first < self.asked.len(),
            ),
            ("C2", !own_order),
            (
                "C3",
                self.asked.len() == expected
                    && one("SELECT count(*) FROM claims") == expected as i64,
            ),
            ("C4", (age - oldest).abs() < DAY_MS),
            (
                "C5",
                self.setting == Setting::Shipped || self.weeks < WEEKS || self.trusted() >= 200,
            ),
        ])
    }

    fn trusted(&self) -> usize {
        self.engine.store.trusted_labels().unwrap().len()
    }

    fn champion(&self) -> Option<String> {
        self.engine
            .store
            .champion_artefact(&self.scope(), RERANKER)
            .unwrap()
            .map(|a| a.id)
    }

    fn plant(&self, label: &str) {
        let store = &self.engine.store;
        let mut weights = [0.0; 7];
        weights[2] = -5.0;
        store
            .promote_artefact(
                &NewArtefact {
                    kind: RERANKER,
                    scope: &self.scope(),
                    base_model: "fused",
                    train_labels_hash: label,
                    payload: json!({ "features": FEATURES, "weights": weights }),
                    gate_report: None,
                },
                now_ms(),
            )
            .unwrap();
        store
            .record_promotion(
                LOCAL_WORKSPACE,
                &self.project,
                &NewPromotion {
                    artefact_id: self.champion().unwrap(),
                    action: PromotionAction::Promoted,
                    score_before: 0.1,
                    score_after: 0.9,
                },
                "lumen",
            )
            .unwrap();
    }

    async fn topics_served_differently(&self) -> usize {
        let mut different = 0;
        for folder in FOLDERS {
            for topic in 0..TOPICS {
                let query = folder.question(topic, 0);
                let on = self.search(folder, &query, Some("end")).await;
                let off = self.search(folder, &query, None).await;
                different += usize::from(served(&on) != served(&off));
            }
        }
        different
    }

    async fn after_taking_back(&self) -> Value {
        let in_use = self.champion().is_some();
        let different = self.topics_served_differently().await;
        self.learn().await;
        let staged = self
            .engine
            .store
            .project_shadow(&self.project)
            .unwrap()
            .is_some();
        json!({
            "order_in_use": in_use,
            "topics_served_differently": different,
            "staged_again": staged || self.champion().is_some(),
        })
    }

    async fn undo_and_reset(&self) -> Value {
        let store = &self.engine.store;
        let planted = self.champion().is_none();
        if planted {
            self.plant("before the undo");
        }
        let changed_before_undo = self.topics_served_differently().await;
        let mut undone = 0;
        while let Some(champion) = self.champion() {
            store
                .undo_project_ranking(LOCAL_WORKSPACE, &self.project, &champion, USER, now_ms())
                .unwrap();
            undone += 1;
        }
        let undo = self.after_taking_back().await;
        self.plant("before the reset");
        let changed_before_reset = self.topics_served_differently().await;
        store
            .reset_project_learning(LOCAL_WORKSPACE, &self.project, now_ms())
            .unwrap();
        let reset = self.after_taking_back().await;
        json!({
            "planted_before_undo": planted,
            "orders_undone": undone,
            "topics_changed_before_undo": changed_before_undo,
            "undo": undo,
            "topics_changed_before_reset": changed_before_reset,
            "reset": reset,
        })
    }

    fn result(&self) -> Value {
        let questions: Vec<Value> = self
            .asked
            .iter()
            .map(|a| {
                json!({
                    "week": a.week,
                    "collection": a.folder.name(),
                    "topic": a.topic,
                    "on": reciprocal(a.on),
                    "off": reciprocal(a.off),
                })
            })
            .collect();
        json!({
            "promoted": self.promoted(),
            "first_promoted_week": self.first_promoted,
            "candidates": self.candidates,
            "refused_by": self.refused,
            "questions": questions,
        })
    }
}

const STREAMS: [People; 3] = [People::User, People::WrongCorrections, People::RepeatedText];

#[tokio::test(flavor = "multi_thread")]
async fn two_simulated_weeks_keep_the_promises_of_the_plan() {
    for setting in [Setting::Shipped, Setting::WhatIf] {
        for people in STREAMS {
            let world = World::live(REHEARSAL, setting, people, 2).await;
            let failed: Vec<&str> = world
                .checks()
                .into_iter()
                .filter_map(|(name, passed)| (!passed).then_some(name))
                .collect();
            assert!(
                failed.is_empty(),
                "{} {}: {failed:?}",
                setting.name(),
                people.name()
            );
            if setting == Setting::WhatIf {
                assert_eq!(world.drawn, world.asked.len());
            }
            if people == People::User {
                let report = world.undo_and_reset().await;
                assert!(report["topics_changed_before_undo"].as_u64() > Some(0));
                assert!(report["topics_changed_before_reset"].as_u64() > Some(0));
                for step in ["undo", "reset"] {
                    assert_eq!(
                        report[step],
                        json!({
                            "order_in_use": false,
                            "topics_served_differently": 0,
                            "staged_again": false,
                        }),
                        "{step}"
                    );
                }
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_seed_asks_the_same_questions_in_both_settings() {
    let asked = |world: &World| -> Vec<String> {
        let db = world.sql();
        let mut rows = db
            .prepare("SELECT id || ' ' || query FROM traces ORDER BY id")
            .unwrap();
        rows.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    let shipped = World::live(REHEARSAL, Setting::Shipped, People::User, 1).await;
    let what_if = World::live(REHEARSAL, Setting::WhatIf, People::User, 1).await;
    let other_seed = World::live(REHEARSAL + 1, Setting::Shipped, People::User, 1).await;
    assert_eq!(asked(&shipped).len(), 20);
    assert_eq!(asked(&shipped), asked(&what_if));
    let texts = |world: &World| -> Vec<String> {
        asked(world)
            .into_iter()
            .filter_map(|line| line.split_once(' ').map(|(_, q)| q.to_string()))
            .collect()
    };
    assert_ne!(texts(&shipped), texts(&other_seed));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "half a simulated year, run by the simulated-use workflow"]
async fn half_a_year_of_simulated_use() {
    let seed: u64 = std::env::var("SIMULATED_USE_SEED")
        .expect("SIMULATED_USE_SEED names the seed")
        .parse()
        .unwrap();
    let out = std::env::var("SIMULATED_USE_OUT").expect("SIMULATED_USE_OUT names the file");
    assert!(seed == REHEARSAL || (1..=5).contains(&seed));
    let mut runs = Vec::new();
    let mut failed = Vec::new();
    for setting in [Setting::Shipped, Setting::WhatIf] {
        for people in STREAMS {
            let world = World::live(seed, setting, people, WEEKS).await;
            let checks = world.checks();
            for (name, passed) in &checks {
                if !passed {
                    failed.push(format!("{} {} {name}", setting.name(), people.name()));
                }
            }
            let mut run = json!({
                "setting": setting.name(),
                "people": people.name(),
                "checks": checks,
                "claims_drawn_for_audit": world.drawn,
                "claims_with_a_trusted_label": world.trusted(),
            });
            let result = world.result();
            let taken_back = match people {
                People::User => world.undo_and_reset().await,
                _ => Value::Null,
            };
            if seed != REHEARSAL {
                run["result"] = result;
                run["taken_back"] = taken_back;
            }
            runs.push(run);
        }
    }
    let report = json!({ "seed": seed, "runs": runs });
    std::fs::write(out, serde_json::to_string_pretty(&report).unwrap()).unwrap();
    assert!(failed.is_empty(), "{failed:?}");
}
