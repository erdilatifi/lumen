use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_store::{
    ConversationChange, ConversationStatus, MadeBy, MessageRole, NewMessage, NewOutput, NewProject,
    NewProjectCollection, NewVersion, OutputKind, Part, PartContent, ProjectFile, Store,
};

fn store(dir: &tempfile::TempDir) -> Store {
    Store::open(&dir.path().join("lumen.db")).unwrap()
}

fn filled(store: &Store) -> String {
    let new = NewProject {
        name: "Harbour".into(),
        goal: "Ship it".into(),
        instructions: "Be short".into(),
        llm_policy: LlmPolicy::RemoteAllowed,
        default_connection_id: None,
    };
    let project = store.create_project("local", &new, "owner").unwrap().id;
    let collection = NewProjectCollection {
        display_name: "Notes".into(),
        llm_policy: LlmPolicy::LocalOnly,
        read_groups: vec!["crew".into()],
    };
    let collection = store
        .create_project_collection("local", &project, &collection)
        .unwrap()
        .collection
        .id;
    let doc = SourceDoc {
        uri: "tides.md".into(),
        title: "Tides".into(),
        kind: DocKind::Markdown,
        language: None,
        text: "High water at noon.".into(),
    };
    store.upsert_document(&collection, &doc).unwrap();
    let talk = store
        .create_conversation("local", &project, "Tides", "owner")
        .unwrap()
        .id;
    let output = NewOutput {
        project_id: project.clone(),
        conversation_id: Some(talk.clone()),
        kind: OutputKind::Document,
        title: "Plan".into(),
        first: NewVersion {
            content: "first".into(),
            made_by: MadeBy::Model,
            message_id: None,
        },
    };
    let output = store.create_output("local", &output, "owner").unwrap().id;
    let second = NewVersion {
        content: "second".into(),
        made_by: MadeBy::User,
        message_id: None,
    };
    store
        .add_output_version("local", &output, &second, "owner")
        .unwrap();
    let question = NewMessage {
        role: MessageRole::User,
        parts: vec![Part::text("When is high water?")],
        ..Default::default()
    };
    let question = store
        .add_message("local", &talk, &question, "owner")
        .unwrap()
        .id;
    let answer = NewMessage {
        parent_id: Some(question),
        role: MessageRole::Assistant,
        parts: vec![
            Part::text("At noon."),
            Part::Known(PartContent::Output { id: output }),
        ],
        ..Default::default()
    };
    store.add_message("local", &talk, &answer, "owner").unwrap();
    let change = ConversationChange {
        status: Some(ConversationStatus::Archived),
        ..Default::default()
    };
    store.update_conversation("local", &talk, &change).unwrap();
    project
}

fn output_of(file: &ProjectFile) -> &str {
    match &file.conversations[0].messages[1].parts[1] {
        Part::Known(PartContent::Output { id }) => id,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_project_moved_to_another_store_has_the_same_content() {
    let (first, second) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (from, to) = (store(&first), store(&second));
    let project = filled(&from);
    let file = from.export_project("local", &project).unwrap();
    let written = serde_json::to_string(&file).unwrap();
    let read: ProjectFile = serde_json::from_str(&written).unwrap();

    let imported = to.import_project("local", &read, "owner").unwrap();
    for collection in &imported.documents {
        for (doc, validity) in &collection.documents {
            to.upsert_dated(&collection.collection_id, doc, validity)
                .unwrap();
        }
    }
    let mut moved = to.export_project("local", &imported.project_id).unwrap();

    assert_ne!(output_of(&moved), output_of(&file));
    assert_eq!(output_of(&moved), moved.outputs[0].id);
    let old = output_of(&file).to_owned();
    moved.outputs[0].id = old.clone();
    moved.conversations[0].messages[1].parts[1] = Part::Known(PartContent::Output { id: old });
    assert_eq!(moved, file);
    assert_eq!(file.collections[0].documents.len(), 1);
    assert_eq!(file.outputs[0].versions.len(), 2);
    let made = to.project("local", &imported.project_id).unwrap().unwrap();
    assert_eq!(made.llm_policy, LlmPolicy::LocalOnly);
}

#[test]
fn a_damaged_or_newer_file_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let project = filled(&store);
    let file = store.export_project("local", &project).unwrap();
    let before = store.projects("local").unwrap().len();

    let mut newer = file.clone();
    newer.format = 2;
    let mut loose = file.clone();
    loose.conversations[0].messages[0].parent = Some(1);
    let mut lost = file.clone();
    lost.outputs[0].conversation = Some(7);
    let mut unnamed = file.clone();
    unnamed.outputs[0].title = String::new();

    for bad in [newer, loose, lost, unnamed] {
        assert!(store.import_project("local", &bad, "owner").is_err());
        assert_eq!(store.projects("local").unwrap().len(), before);
    }
}
