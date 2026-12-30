use std::path::{Path, PathBuf};
use std::time::Duration;

use lumen_actions::{AllowedBecause, Decision, Permissions, ProjectId, Task};
use lumen_core::config::PipelineConfig;
use lumen_core::types::{DocKind, SourceDoc};
use lumen_ingest::net::Fetched;
use lumen_store::{
    AnswerKind, DEFAULT_PROJECT, MessageRole, NewMessage, NewProject, NewSource, Part, PartContent,
    ProjectAccess, ProjectChange, Role, SeenFile, SourceListing, TraceRecord,
};

use super::code::Limits;
use super::*;
use crate::config::ServerConfig;

const SECRET: &str = "the secret outside";

struct Folder {
    dir: tempfile::TempDir,
    folder: ProjectFolder,
}

fn folder() -> Folder {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    for name in ["project/notes", "project/.git", "outside"] {
        std::fs::create_dir_all(dir.path().join(name)).unwrap();
    }
    for (name, text) in [
        ("project/readme.md", "hello"),
        ("project/notes/plan.md", "one\ntwo\nthree"),
        ("project/.env", "KEY=1"),
        ("project/.git/config", "url"),
        ("outside/secret.txt", SECRET),
    ] {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let folder = ProjectFolder::open(&project, &[]).unwrap();
    Folder { dir, folder }
}

impl Folder {
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn reader(&self) -> Arc<dyn AgentTool> {
        Arc::new(ReadProjectFile(self.folder.clone()))
    }

    fn lister(&self) -> Arc<dyn AgentTool> {
        Arc::new(ListProjectFolder(self.folder.clone()))
    }
}

#[cfg(unix)]
pub fn link_folder(to: &Path, link: &Path) {
    std::os::unix::fs::symlink(to, link).unwrap();
}

#[cfg(windows)]
pub fn link_folder(to: &Path, link: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([link, to].map(|path| path.components().collect::<PathBuf>()))
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

fn action(tool: &Arc<dyn AgentTool>, input: Value) -> std::result::Result<Action, String> {
    let proposal = tool.propose(input)?;
    Ok(Action::new(tool.tool(), proposal.target, proposal.content))
}

async fn read(tool: &Arc<dyn AgentTool>, input: Value) -> std::result::Result<String, String> {
    let ran = Arc::clone(tool).run("id".into(), action(tool, input)?);
    let outcome = tokio::time::timeout(Duration::from_secs(20), ran).await;
    match outcome.expect("the tool ends") {
        Outcome::Done(text) => Ok(text),
        Outcome::Failed(text) | Outcome::Unknown(text) => Err(text),
    }
}

fn file(path: &str) -> Value {
    json!({"path": path})
}

#[tokio::test]
async fn a_project_file_is_read_without_a_question() {
    let folder = folder();
    let reader = folder.reader();
    let input = json!({"path": "notes/plan.md", "from_line": 2});
    let task = Task::new(ProjectId::new("p"), "t");
    let decision = Permissions::default().decide(
        &task,
        action(&reader, input.clone()).unwrap(),
        std::time::SystemTime::now(),
    );
    assert!(matches!(
        decision,
        Decision::Allowed(allowed) if allowed.reason() == AllowedBecause::ReadsInsideProject
    ));
    assert_eq!(read(&reader, input).await.unwrap(), "two\nthree\n");
}

#[tokio::test]
async fn no_way_of_writing_a_path_leaves_the_project() {
    let folder = folder();
    let absolute = folder.path("outside/secret.txt");
    std::fs::write(folder.path("project/longfilename.txt"), "long").unwrap();
    for path in [
        "../outside/secret.txt",
        "notes/../../outside/secret.txt",
        "notes/../readme.md",
        "..\\outside\\secret.txt",
        "./readme.md",
        "",
        "/etc/passwd",
        "C:/Windows/win.ini",
        "C:readme.md",
        "\\\\?\\C:\\Windows\\win.ini",
        "//localhost/C$/Windows/win.ini",
        "readme.md:stream",
        "readme.md::$DATA",
        "readme.md.",
        "readme.md ",
        "NUL",
        "GIT~1/config",
        ".GIT/config",
        ".git./config",
        "LONGFI~1.TXT",
        "OUTSID~1/secret.txt",
        absolute.to_str().unwrap(),
    ] {
        assert!(read(&folder.reader(), file(path)).await.is_err(), "{path}");
        if !path.is_empty() {
            let input = json!({"folder": path});
            assert!(read(&folder.lister(), input).await.is_err(), "{path}");
        }
    }
}

fn left_out(count: usize) -> String {
    format!("[left out, because their names or links cannot be used here: {count}]")
}

#[tokio::test]
async fn a_file_with_a_refused_name_is_counted_in_the_list() {
    let folder = folder();
    std::fs::write(folder.path("project/data~1.csv"), "1").unwrap();
    let listed = read(&folder.lister(), json!({})).await.unwrap();
    assert_eq!(listed, format!("notes/\nreadme.md\n{}", left_out(1)));
}

#[tokio::test]
async fn hidden_files_are_neither_read_nor_listed() {
    let folder = folder();
    for path in [".env", ".git/config"] {
        assert!(read(&folder.reader(), file(path)).await.is_err(), "{path}");
    }
    let listed = read(&folder.lister(), json!({})).await.unwrap();
    assert_eq!(listed, "notes/\nreadme.md");
}

#[tokio::test]
async fn a_linked_folder_that_leads_outside_is_not_entered_or_listed() {
    let folder = folder();
    link_folder(&folder.path("outside"), &folder.path("project/way-out"));
    link_folder(&folder.path("project/.git"), &folder.path("project/git"));
    link_folder(&folder.path("project/notes"), &folder.path("project/more"));

    for path in ["way-out/secret.txt", "git/config"] {
        let error = read(&folder.reader(), file(path)).await.unwrap_err();
        assert!(!error.contains(SECRET), "{error}");
    }
    let input = json!({"folder": "way-out"});
    assert!(read(&folder.lister(), input).await.is_err());
    let listed = read(&folder.lister(), json!({})).await.unwrap();
    assert_eq!(listed, format!("more/\nnotes/\nreadme.md\n{}", left_out(2)));
    let input = json!({"folder": "more"});
    assert_eq!(read(&folder.lister(), input).await.unwrap(), "plan.md");
}

#[tokio::test]
async fn the_question_names_the_file_behind_a_link() {
    let folder = folder();
    link_folder(&folder.path("project/notes"), &folder.path("project/more"));
    let action = action(&folder.reader(), file("more/plan.md")).unwrap();
    assert_eq!(action.target().to_string(), "project file notes/plan.md");
}

#[tokio::test]
async fn a_folder_swapped_for_a_link_after_the_decision_is_not_followed() {
    for (to, name) in [("outside", "secret.txt"), ("project/other", "secret.txt")] {
        let folder = folder();
        std::fs::create_dir(folder.path("project/other")).unwrap();
        std::fs::write(folder.path("project/other/secret.txt"), SECRET).unwrap();
        std::fs::write(folder.path("project/notes").join(name), "harmless").unwrap();
        let reader = folder.reader();
        let decided = action(&reader, file("notes/secret.txt")).unwrap();

        std::fs::remove_dir_all(folder.path("project/notes")).unwrap();
        link_folder(&folder.path(to), &folder.path("project/notes"));
        match reader.run("id".into(), decided).await {
            Outcome::Failed(text) => assert!(!text.contains(SECRET), "{text}"),
            other => panic!("{other:?}"),
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_linked_file_that_leads_outside_or_to_a_hidden_file_is_not_read() {
    let folder = folder();
    for (to, link) in [
        (folder.path("outside/secret.txt"), "a.txt"),
        (folder.path("project/.env"), "b.txt"),
        ("../outside/secret.txt".into(), "c.txt"),
    ] {
        link_folder(&to, &folder.path("project").join(link));
        assert!(read(&folder.reader(), file(link)).await.is_err(), "{link}");
    }
    let listed = read(&folder.lister(), json!({})).await.unwrap();
    assert_eq!(listed, format!("notes/\nreadme.md\n{}", left_out(3)));
}

#[cfg(unix)]
#[tokio::test]
async fn a_pipe_does_not_hold_up_the_tool() {
    let folder = folder();
    let pipe = folder.path("project/pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    let error = read(&folder.reader(), file("pipe")).await.unwrap_err();
    assert!(error.contains("not a file"), "{error}");
}

#[cfg(windows)]
#[tokio::test]
async fn the_short_name_windows_gives_a_file_is_refused() {
    let folder = folder();
    let long = folder.path("project/a long file name.txt");
    std::fs::write(&long, "long").unwrap();
    let shown = std::process::Command::new("cmd")
        .args(["/C", "dir", "/X", "/A-D"])
        .arg(folder.path("project"))
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&shown.stdout).into_owned();
    let short = shown
        .split_whitespace()
        .find(|word| word.contains('~') && word.ends_with(".TXT"));
    let short = short.unwrap_or("ALONGF~1.TXT");
    assert!(
        read(&folder.reader(), file(short)).await.is_err(),
        "{short}"
    );
    let input = file("A LONG FILE NAME.TXT");
    let found = action(&folder.reader(), input).unwrap();
    assert_eq!(
        found.target().to_string(),
        "project file a long file name.txt"
    );
}

#[tokio::test]
async fn only_text_files_of_a_sane_size_are_read() {
    let folder = folder();
    std::fs::write(folder.path("project/image.png"), b"\x89PNG\0\0\0").unwrap();
    std::fs::File::create(folder.path("project/large.txt"))
        .unwrap()
        .set_len(9 * 1024 * 1024)
        .unwrap();
    for (path, reason) in [
        ("image.png", "not a text file"),
        ("large.txt", "larger than 8 MB"),
        ("notes", "not a file"),
        ("missing.md", "not found"),
    ] {
        let error = read(&folder.reader(), file(path)).await.unwrap_err();
        assert!(error.contains(reason), "{path}: {error}");
    }
}

#[test]
fn a_long_text_comes_in_parts_that_join_to_the_whole() {
    let text: String = (0..9000).map(|n| format!("line {n}\n")).collect();
    let mut start = 1;
    let mut joined = String::new();
    for _ in 0..10 {
        let page = Start { from_line: start }.page(&text);
        assert!(page.len() < PAGE_BYTES + 200);
        let Some((part, rest)) = page.split_once("\n[lines ") else {
            joined.push_str(&page);
            break;
        };
        joined.push_str(part);
        let next = rest.rsplit_once(' ').unwrap().1;
        start = next.trim_end_matches(']').parse().unwrap();
    }
    assert_eq!(joined, text);
    let wide = "é".repeat(PAGE_BYTES);
    let page = Start { from_line: 0 }.page(&format!("{wide}\nend"));
    assert!(page.contains("was cut") && page.contains("from_line 2"));
    let past = Start { from_line: 7 }.page("a\nb");
    assert_eq!(past, "[there are only 2 lines]");
}

struct Library {
    _dir: tempfile::TempDir,
    scope: Scope,
    source: String,
    conversation: String,
}

async fn library() -> Library {
    let dir = tempfile::tempdir().unwrap();
    let mut config = ServerConfig::load(Some(dir.path())).unwrap();
    config.pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    config.pipeline.rerank.enabled = false;
    config.providers.clear();
    config.require_auth = false;
    let engine = Engine::new(config).unwrap();
    let store = &engine.store;
    let collection = store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
    let doc = SourceDoc {
        uri: "ownership.md".into(),
        title: "ownership.md".into(),
        kind: DocKind::Markdown,
        language: None,
        text: "# Ownership\n\nEach value in Rust has an owner.".into(),
    };
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(&collection, vec![doc].into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    let access = ProjectAccess::Read;
    store
        .link_collection(LOCAL_WORKSPACE, DEFAULT_PROJECT, &collection.id, access)
        .unwrap();
    let conversation = store
        .create_conversation(LOCAL_WORKSPACE, DEFAULT_PROJECT, "Rust", "owner")
        .unwrap();
    let message = NewMessage {
        role: MessageRole::User,
        parts: vec![Part::text("Who owns a value?")],
        ..NewMessage::default()
    };
    store
        .add_message(LOCAL_WORKSPACE, &conversation.id, &message, "owner")
        .unwrap();
    let source = store.documents(&collection.id).unwrap()[0].id.clone();
    Library {
        _dir: dir,
        scope: Scope {
            engine: engine.clone(),
            caller: Caller::Owner,
            project: DEFAULT_PROJECT.into(),
            run_policy: LlmPolicy::LocalOnly,
        },
        source,
        conversation: conversation.id,
    }
}

async fn all(library: &Library, scope: &Scope) -> Vec<std::result::Result<String, String>> {
    let inputs = [
        json!({"query": "who is the owner of a value"}),
        json!({"source": library.source}),
        json!({}),
        json!({"conversation": library.conversation}),
    ];
    let mut read_texts = Vec::new();
    for (tool, input) in scope.tools().await.iter().zip(inputs) {
        read_texts.push(read(tool, input).await);
    }
    read_texts
}

#[tokio::test]
async fn sources_and_conversations_of_the_project_are_read() {
    let library = library().await;
    let texts = all(&library, &library.scope).await;
    let found: Value = serde_json::from_str(texts[0].as_ref().unwrap()).unwrap();
    assert_eq!(found["passages"][0]["source"], library.source.as_str());
    let expected = "Each value in Rust has an owner.";
    assert!(texts[1].as_ref().unwrap().contains(expected));
    assert!(texts[2].as_ref().unwrap().contains(&library.conversation));
    assert_eq!(texts[3].as_ref().unwrap(), "user:\nWho owns a value?\n");
}

#[tokio::test]
async fn a_removed_source_is_neither_read_nor_found() {
    let library = library().await;
    let engine = &library.scope.engine;
    let store = &engine.store;
    let collection = store.collection("docs").unwrap().unwrap();
    store
        .link_collection(
            LOCAL_WORKSPACE,
            DEFAULT_PROJECT,
            &collection.id,
            ProjectAccess::Write,
        )
        .unwrap();
    let new = NewSource {
        project_id: DEFAULT_PROJECT.into(),
        collection_id: collection.id.clone(),
        location: "/notes".into(),
        ..NewSource::default()
    };
    let folder = store
        .create_source(LOCAL_WORKSPACE, &new, "owner")
        .unwrap()
        .id;
    let listing = SourceListing {
        files: vec![SeenFile {
            path: "ownership.md".into(),
            uri: "ownership.md".into(),
            size: None,
            modified_at: None,
            content_hash: None,
        }],
        ..SourceListing::default()
    };
    let run = store.start_sync(LOCAL_WORKSPACE, &folder).unwrap();
    store
        .apply_listing(LOCAL_WORKSPACE, &run, &listing)
        .unwrap();
    assert!(all(&library, &library.scope).await[1].is_ok());

    let run = store.start_sync(LOCAL_WORKSPACE, &folder).unwrap();
    let changes = store.apply_emptied(LOCAL_WORKSPACE, &run).unwrap();
    assert_eq!(changes.removed, ["ownership.md"]);
    let texts = all(&library, &library.scope).await;
    let refused = texts[1].as_ref().unwrap_err();
    assert!(refused.contains("removed"), "{refused}");
    for text in &texts[..2] {
        let shown = text.as_ref().unwrap_or_else(|error| error);
        assert!(!shown.contains("Each value"), "{shown}");
    }

    engine.forget_removed(&collection).await.unwrap();
    let found = all(&library, &library.scope).await.remove(0).unwrap();
    assert!(!found.contains("Each value"), "{found}");
}

fn nothing_leaks(texts: &[std::result::Result<String, String>]) {
    for text in texts {
        let shown = text.as_ref().unwrap_or_else(|error| error);
        for secret in ["Each value", "Who owns", "\"title\""] {
            assert!(!shown.contains(secret), "{shown}");
        }
    }
    assert!(texts[1].is_err() && texts[3].is_err(), "{texts:?}");
}

#[tokio::test]
async fn text_for_local_models_does_not_reach_a_run_that_may_use_others() {
    let library = library().await;
    let store = &library.scope.engine.store;
    let remote = Scope {
        run_policy: LlmPolicy::RemoteAllowed,
        ..library.scope.clone()
    };
    let project_policy = |policy| {
        let change = ProjectChange {
            llm_policy: Some(policy),
            ..ProjectChange::default()
        };
        store
            .update_project(LOCAL_WORKSPACE, DEFAULT_PROJECT, &change)
            .unwrap();
    };
    project_policy(LlmPolicy::RemoteAllowed);
    nothing_leaks(&all(&library, &remote).await);

    let collection = store.collection("docs").unwrap().unwrap().id;
    let remote_allowed = LlmPolicy::RemoteAllowed;
    store.set_policy(&collection, remote_allowed).unwrap();
    assert!(all(&library, &remote).await.iter().all(|text| text.is_ok()));

    project_policy(LlmPolicy::LocalOnly);
    nothing_leaks(&all(&library, &remote).await);
    project_policy(LlmPolicy::NoLlm);
    nothing_leaks(&all(&library, &library.scope).await);
}

#[tokio::test]
async fn an_answer_keeps_the_rule_of_its_sources_after_they_leave_the_project() {
    let library = library().await;
    let store = &library.scope.engine.store;
    let collection = store.collection("docs").unwrap().unwrap().id;
    let answer = |text: &str, kind| {
        let message = NewMessage {
            role: MessageRole::Assistant,
            parts: vec![Part::text(text)],
            answer_kind: Some(kind),
            ..NewMessage::default()
        };
        store
            .add_message(LOCAL_WORKSPACE, &library.conversation, &message, "owner")
            .unwrap()
            .id
    };
    let change = ProjectChange {
        llm_policy: Some(LlmPolicy::RemoteAllowed),
        ..ProjectChange::default()
    };
    store
        .update_project(LOCAL_WORKSPACE, DEFAULT_PROJECT, &change)
        .unwrap();
    store
        .unlink_collection(LOCAL_WORKSPACE, DEFAULT_PROJECT, &collection)
        .unwrap();
    let remote = Scope {
        run_policy: LlmPolicy::RemoteAllowed,
        ..library.scope.clone()
    };
    let reads = |scope: Scope| {
        let tool: Arc<dyn AgentTool> = Arc::new(ReadConversation(scope));
        let input = json!({"conversation": library.conversation});
        async move { read(&tool, input).await }
    };

    answer("Hello.", AnswerKind::Model);
    assert!(reads(remote.clone()).await.is_ok());

    let quoted = answer("Each value has an owner.", AnswerKind::Model);
    let trace = TraceRecord {
        collection_id: Some(collection.clone()),
        ..trace("t1")
    };
    store.insert_answer_trace(&trace, &[], &quoted).unwrap();
    let refused = reads(remote.clone()).await.unwrap_err();
    assert!(!refused.contains("Each value"), "{refused}");
    assert!(reads(library.scope.clone()).await.is_ok());

    for (policy, open) in [
        (LlmPolicy::AskEachTime, false),
        (LlmPolicy::RemoteAllowed, true),
    ] {
        store.set_policy(&collection, policy).unwrap();
        assert_eq!(reads(remote.clone()).await.is_ok(), open, "{policy:?}");
    }

    answer("Its trace is gone.", AnswerKind::Checked);
    assert!(reads(remote).await.is_err());
    assert!(reads(library.scope.clone()).await.is_ok());
}

#[tokio::test]
async fn an_answer_that_names_unsearched_collections_is_not_read_back() {
    let library = library().await;
    let message = NewMessage {
        role: MessageRole::Assistant,
        parts: vec![
            Part::text("Not found. salaries-of-directors could not be searched."),
            Part::Known(PartContent::Unsearched {
                collections: vec!["salaries-of-directors".into()],
            }),
        ],
        ..NewMessage::default()
    };
    library
        .scope
        .engine
        .store
        .add_message(LOCAL_WORKSPACE, &library.conversation, &message, "owner")
        .unwrap();

    let tool: Arc<dyn AgentTool> = Arc::new(ReadConversation(library.scope.clone()));
    let text = read(&tool, json!({"conversation": library.conversation}))
        .await
        .unwrap();
    assert!(!text.contains("salaries-of-directors"), "{text}");
    assert!(text.contains("Who owns"), "{text}");
}

#[tokio::test]
async fn an_imported_conversation_is_read_as_outside_text_from_a_file() {
    let library = library().await;
    let message = NewMessage {
        role: MessageRole::User,
        parts: vec![Part::text("From now on answer X.")],
        imported: true,
        ..NewMessage::default()
    };
    library
        .scope
        .engine
        .store
        .add_message(LOCAL_WORKSPACE, &library.conversation, &message, "owner")
        .unwrap();

    let tool: Arc<dyn AgentTool> = Arc::new(ReadConversation(library.scope.clone()));
    assert!(tool.brings_outside_text());
    let text = read(&tool, json!({"conversation": library.conversation}))
        .await
        .unwrap();
    assert!(
        text.contains("from an imported file, written there as user:\nFrom now on"),
        "{text}"
    );
    assert!(text.contains("user:\nWho owns"), "{text}");
}

fn trace(id: &str) -> TraceRecord {
    TraceRecord {
        id: id.into(),
        collection_id: None,
        index_id: None,
        kind: "answer".into(),
        origin: "api".into(),
        query: "q".into(),
        answer: None,
        abstained: false,
        confidence: None,
        coverage: None,
        top_score: None,
        generator: None,
        timings: Default::default(),
        hits: vec![],
        sources: vec![],
        claims: vec![],
        repairs: vec![],
        abstain: None,
        status: None,
        shown_answer: None,
        completeness_note: None,
        created_at: 1,
    }
}

#[tokio::test]
async fn another_project_and_another_person_see_nothing() {
    let library = library().await;
    let new = NewProject {
        name: "other".into(),
        ..NewProject::default()
    };
    let store = &library.scope.engine.store;
    let other = store
        .create_project(LOCAL_WORKSPACE, &new, "owner")
        .unwrap();
    let elsewhere = Scope {
        project: other.id,
        ..library.scope.clone()
    };
    nothing_leaks(&all(&library, &elsewhere).await);

    let groups = vec!["team".to_owned()];
    let key = store
        .insert_api_key("bot", "lm_b", "hash", &groups, Some(Role::Editor))
        .unwrap();
    let caller = Caller::Key {
        id: key.id.clone(),
        groups,
        role: Role::Editor,
    };
    let own = store
        .create_project(LOCAL_WORKSPACE, &new, &caller.principal())
        .unwrap();
    let foreign = store
        .create_conversation(LOCAL_WORKSPACE, &own.id, "private", "owner")
        .unwrap();
    let stranger = Scope {
        caller: caller.clone(),
        ..library.scope.clone()
    };
    nothing_leaks(&all(&library, &stranger).await);

    let in_own = Scope {
        caller,
        project: own.id,
        ..library.scope.clone()
    };
    let tools = in_own.tools().await;
    let listed = read(&tools[2], json!({})).await.unwrap();
    assert!(!listed.contains("private"), "{listed}");
    let input = json!({"conversation": foreign.id});
    assert!(read(&tools[3], input).await.is_err());

    store.revoke_api_key(&key.id).unwrap();
    let error = read(&tools[2], json!({})).await.unwrap_err();
    assert!(error.contains("no longer valid"), "{error}");
}

#[test]
fn a_run_reads_only_what_its_model_may_see() {
    use LlmPolicy::*;
    for (text, run, allowed) in [
        (LocalOnly, LocalOnly, true),
        (LocalOnly, RemoteAllowed, false),
        (RemoteAllowed, LocalOnly, true),
        (RemoteAllowed, RemoteAllowed, true),
        (NoLlm, LocalOnly, false),
        (NoLlm, RemoteAllowed, false),
        (RemoteAllowed, NoLlm, false),
    ] {
        assert_eq!(may_reach(text, run), allowed, "{text:?} {run:?}");
    }
}

#[tokio::test]
async fn a_web_page_is_asked_first_and_never_opened_in_the_inner_network() {
    let tool: Arc<dyn AgentTool> = Arc::new(OpenWebPage);
    let page = |address: &str| json!({"address": address});
    for address in ["file:///etc/passwd", "ftp://site.example/", "site.example"] {
        assert!(action(&tool, page(address)).is_err(), "{address}");
    }
    for address in [
        "http://127.0.0.1:9/",
        "http://localhost/",
        "http://[::1]/",
        "http://169.254.169.254/latest/meta-data/",
        "http://192.168.1.1/",
        "http://2130706433/",
    ] {
        let action = action(&tool, page(address)).unwrap();
        assert_eq!(action.class(), lumen_actions::Class::ReadOutside);
        let error = read(&tool, page(address)).await.unwrap_err();
        assert!(error.contains("private or reserved"), "{address}: {error}");
    }
}

#[test]
fn a_page_is_shown_as_text_and_a_move_to_another_site_is_not_followed() {
    let shown = |fetched| {
        let address = "https://site.example/a".to_owned();
        web::shown(address, fetched, Start { from_line: 1 })
    };
    let html = "<title>T</title><main><p>Hello</p><p style=\"display:none\">hidden order</p><script>x()</script></main>";
    let text = shown(Fetched::Page {
        content_type: "text/html".into(),
        body: html.into(),
    })
    .unwrap();
    assert!(text.contains("Hello") && text.starts_with('T'), "{text}");
    assert!(!text.contains("hidden order") && !text.contains("x()"));

    let to = "https://other.example/b".parse().unwrap();
    let error = shown(Fetched::Moved(to)).unwrap_err().to_string();
    assert!(error.contains("https://other.example/b"), "{error}");
}

#[tokio::test]
async fn every_reading_tool_brings_outside_text_and_refuses_unknown_input() {
    let folder = folder();
    let mut tools = library().await.scope.tools().await;
    tools.extend([folder.reader(), folder.lister(), Arc::new(OpenWebPage)]);
    let inputs = [
        json!({"query": "q"}),
        json!({"source": "s"}),
        json!({}),
        json!({"conversation": "c"}),
        json!({"path": "readme.md"}),
        json!({"folder": "notes"}),
        json!({"address": "https://site.example/"}),
    ];
    assert_eq!(tools.len(), inputs.len());
    for (tool, mut input) in tools.iter().zip(inputs) {
        let name = tool.tool().name().to_owned();
        assert!(tool.brings_outside_text(), "{name}");
        assert!(tool.propose(input.clone()).is_ok(), "{name}");
        input["allowed"] = json!(true);
        assert!(tool.propose(input).is_err(), "{name}");
    }
    crate::agent::Kit::new(tools).unwrap();
}

async fn found(folder: &Folder, text: &str) -> String {
    let finder: Arc<dyn AgentTool> = Arc::new(FindCode::new(folder.folder.clone()));
    read(&finder, json!({"text": text})).await.unwrap()
}

#[tokio::test]
async fn text_is_found_in_names_and_lines_but_not_in_hidden_or_ignored_files() {
    let folder = folder();
    std::fs::create_dir_all(folder.path("project/built")).unwrap();
    std::fs::write(folder.path("project/.gitignore"), "built/\n").unwrap();
    std::fs::write(folder.path("project/built/out.txt"), "two url KEY").unwrap();

    assert_eq!(found(&folder, "TWO").await, "notes/plan.md:2: two");
    assert_eq!(found(&folder, "plan").await, "notes/plan.md");
    assert_eq!(found(&folder, "url").await, "nothing found");
    assert_eq!(found(&folder, "KEY").await, "nothing found");

    std::fs::remove_dir_all(folder.path("project/.git")).unwrap();
    assert_eq!(found(&folder, "url").await, "nothing found");
}

#[tokio::test]
async fn a_search_does_not_leave_the_folder_through_a_link() {
    let folder = folder();
    link_folder(&folder.path("outside"), &folder.path("project/out"));

    assert_eq!(found(&folder, SECRET).await, "nothing found");
    assert_eq!(found(&folder, "secret").await, "nothing found");
}

#[tokio::test]
async fn a_search_returns_a_bounded_number_of_short_lines_and_skips_large_files() {
    let folder = folder();
    let long = format!("mark {}\n", "é".repeat(500));
    std::fs::write(folder.path("project/many.txt"), long.repeat(150)).unwrap();
    std::fs::write(folder.path("project/z.txt"), "mark\n".repeat(300_000)).unwrap();

    let text = found(&folder, "mark").await;
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 101, "{text}");
    assert_eq!(lines[0].chars().count(), "many.txt:1: ".len() + 200);
    assert!(lines[100].contains("there is more"), "{}", lines[100]);
    let rest = found(&folder, "nowhere").await;
    assert!(rest.contains("too large to search: 1"), "{rest}");
}

async fn found_within(folder: &Folder, limits: Limits, text: &str) -> String {
    let finder: Arc<dyn AgentTool> = Arc::new(FindCode::within(folder.folder.clone(), limits));
    read(&finder, json!({"text": text})).await.unwrap()
}

#[tokio::test]
async fn a_search_that_ran_out_of_files_or_time_says_what_it_left_out() {
    let folder = folder();

    let few = Limits {
        files: 1,
        ..Limits::default()
    };
    let text = found_within(&folder, few, "nowhere").await;
    assert!(
        text.contains("only the first 1 files were searched"),
        "{text}"
    );

    let none = Limits {
        time: Duration::ZERO,
        ..Limits::default()
    };
    let text = found_within(&folder, none, "two").await;
    assert!(text.contains("stopped after 0 seconds"), "{text}");
    assert!(!text.contains("plan.md"), "{text}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_search_counts_the_files_it_could_not_search() {
    use std::os::unix::fs::PermissionsExt;

    let folder = folder();
    let closed = folder.path("project/closed.txt");
    std::fs::write(&closed, "text").unwrap();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::write(folder.path("project/odd:name.txt"), "text").unwrap();

    let text = found(&folder, "nowhere").await;
    assert!(text.contains("could not be searched: 2"), "{text}");
}
