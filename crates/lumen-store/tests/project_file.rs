use lumen_core::Error;
use lumen_core::events::SectionLabel;
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_store::{
    AnswerKind, ConversationChange, ConversationSearch, ConversationStatus, LEFT_OUT,
    MAX_PROJECT_ENTRIES, MAX_PROJECT_TEXT_BYTES, MadeBy, MessageRole, NOT_IN_THE_FILE, NewMessage,
    NewOutput, NewProject, NewProjectCollection, NewVersion, OutputKind, Part, PartContent,
    ProjectChange, ProjectFile, Store,
};

fn store(dir: &tempfile::TempDir) -> Store {
    Store::open(&dir.path().join("lumen.db")).unwrap()
}

fn section(label: SectionLabel) -> Part {
    Part::Known(PartContent::Section {
        label,
        text: "High water is at noon.".into(),
    })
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
            ..NewVersion::default()
        },
    };
    let output = store.create_output("local", &output, "owner").unwrap().id;
    let second = NewVersion {
        content: "second".into(),
        made_by: MadeBy::User,
        ..NewVersion::default()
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
            section(SectionLabel::Checked),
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
    assert_eq!(to.unindexed_imports().unwrap(), imported.collections);
    let mut moved = to.export_project("local", &imported.project_id).unwrap();

    assert_ne!(output_of(&moved), output_of(&file));
    assert_eq!(output_of(&moved), moved.outputs[0].id);
    let old = output_of(&file).to_owned();
    moved.outputs[0].id = old.clone();
    moved.conversations[0].messages[1].parts[1] = Part::Known(PartContent::Output { id: old });
    assert_eq!(file.instructions, "Be short");
    let mut expected = file.clone();
    expected.conversations[0].messages[1].parts[2] = section(SectionLabel::Unchecked);
    expected.outputs[0].versions[1].made_by = MadeBy::Model;
    assert_eq!(moved, expected);
    assert_eq!(file.left_out, LEFT_OUT);
    assert_eq!(file.collections[0].documents.len(), 1);
    assert_eq!(file.outputs[0].versions.len(), 2);
    let made = to.project("local", &imported.project_id).unwrap().unwrap();
    assert_eq!(made.llm_policy, LlmPolicy::LocalOnly);
    assert!(made.instructions_held && made.goal_held);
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

fn rows(dir: &tempfile::TempDir) -> Vec<(String, i64)> {
    let conn = rusqlite::Connection::open(dir.path().join("lumen.db")).unwrap();
    let mut tables = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap();
    let names: Vec<String> = tables
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    names
        .into_iter()
        .map(|name| {
            let count = format!("SELECT COUNT(*) FROM \"{name}\"");
            let count = conn.query_row(&count, [], |r| r.get(0)).unwrap();
            (name, count)
        })
        .collect()
}

#[test]
fn an_id_from_the_file_never_reaches_what_is_already_here() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let other = filled(&store);
    let mut file = store.export_project("local", &other).unwrap();
    let theirs = file.outputs[0].id.clone();
    file.outputs.clear();
    let newer: Part =
        serde_json::from_value(serde_json::json!({"version": 99, "type": "later", "id": theirs}))
            .unwrap();
    file.conversations[0].messages[1].parts = vec![
        Part::Known(PartContent::Output { id: theirs.clone() }),
        Part::Known(PartContent::Image { id: theirs.clone() }),
        Part::Known(PartContent::File { id: theirs.clone() }),
        newer,
    ];

    let imported = store.import_project("local", &file, "owner").unwrap();

    let moved = store.export_project("local", &imported.project_id).unwrap();
    let parts = &moved.conversations[0].messages[1].parts;
    assert_eq!(parts, &vec![Part::text(NOT_IN_THE_FILE); 4]);
}

#[test]
fn nothing_in_a_file_counts_as_checked_here() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let project = filled(&store);
    let mut file = store.export_project("local", &project).unwrap();
    file.conversations[0].messages[1].answer_kind = Some(AnswerKind::Checked);
    for version in &mut file.outputs[0].versions {
        version.made_by = MadeBy::User;
    }

    let imported = store.import_project("local", &file, "owner").unwrap();

    let moved = store.export_project("local", &imported.project_id).unwrap();
    let answer = &moved.conversations[0].messages[1];
    assert_eq!(answer.answer_kind, Some(AnswerKind::Model));
    let made = moved.outputs[0].versions.iter().map(|v| v.made_by);
    assert_eq!(made.collect::<Vec<_>>(), [MadeBy::Model, MadeBy::Model]);
}

#[test]
fn an_import_that_fails_halfway_leaves_no_row() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let project = filled(&store);
    let mut file = store.export_project("local", &project).unwrap();
    file.outputs[0].title = String::new();
    let before = rows(&dir);

    assert!(store.import_project("local", &file, "owner").is_err());

    assert_eq!(rows(&dir), before);
}

#[test]
fn a_file_with_too_much_text_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let project = filled(&store);
    let mut file = store.export_project("local", &project).unwrap();
    file.collections[0].documents[0].text = "a".repeat(MAX_PROJECT_TEXT_BYTES);

    let refused = store.import_project("local", &file, "owner").err().unwrap();

    assert!(refused.to_string().contains("64 MB"), "{refused}");
}

#[test]
fn an_import_keeps_its_documents_until_they_are_indexed() {
    let (first, second) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (from, to) = (store(&first), store(&second));
    let file = from.export_project("local", &filled(&from)).unwrap();

    let imported = to.import_project("local", &file, "owner").unwrap();

    let collection = &imported.collections[0];
    assert_eq!(to.documents(collection).unwrap().len(), 1);
    assert_eq!(to.unindexed_imports().unwrap(), imported.collections);
    to.import_indexed(collection).unwrap();
    assert!(to.unindexed_imports().unwrap().is_empty());
}

#[test]
fn a_file_an_import_would_refuse_is_not_made_or_taken() {
    let (first, second) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (from, to) = (store(&first), store(&second));
    let project = filled(&from);
    let file = from.export_project("local", &project).unwrap();

    let mut wide = file.clone();
    wide.collections[0].documents[0].text = "\u{1}".repeat(14 * 1024 * 1024);
    assert!(matches!(
        to.import_project("local", &wide, "owner"),
        Err(Error::Invalid(_))
    ));
    let collection = from.project_collections("local", &project).unwrap()[0]
        .collection
        .id
        .clone();
    from.upsert_document(
        &collection,
        &SourceDoc {
            uri: "wide.txt".into(),
            title: "Wide".into(),
            kind: DocKind::Text,
            language: None,
            text: "\u{1}".repeat(14 * 1024 * 1024),
        },
    )
    .unwrap();
    assert!(matches!(
        from.export_project("local", &project),
        Err(Error::Invalid(_))
    ));

    let mut many = file.clone();
    let message = many.conversations[0].messages[0].clone();
    many.conversations[0].messages = vec![message; MAX_PROJECT_ENTRIES];
    assert!(matches!(
        to.import_project("local", &many, "owner"),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn every_imported_message_stays_marked_and_later_ones_do_not() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let project = filled(&store);
    let file = store.export_project("local", &project).unwrap();
    let talk_of = |project: &str| {
        let search = ConversationSearch {
            project: Some(project.to_owned()),
            ..Default::default()
        };
        store.conversations("local", &search).unwrap()[0].id.clone()
    };
    let marks = |project: &str| {
        let messages = store.messages("local", &talk_of(project)).unwrap();
        messages.iter().map(|m| m.imported).collect::<Vec<_>>()
    };
    assert_eq!(marks(&project), [false, false]);

    let imported = store.import_project("local", &file, "owner").unwrap();
    assert_eq!(marks(&imported.project_id), [true, true]);

    let change = ProjectChange {
        accept_imported: true,
        ..Default::default()
    };
    store
        .update_project("local", &imported.project_id, &change)
        .unwrap();
    let talk = talk_of(&imported.project_id);
    let own = NewMessage {
        role: MessageRole::User,
        parts: vec![Part::text("And low water?")],
        ..Default::default()
    };
    store.add_message("local", &talk, &own, "owner").unwrap();
    assert_eq!(marks(&imported.project_id), [true, true, false]);

    let again = store.export_project("local", &imported.project_id).unwrap();
    let again = store.import_project("local", &again, "owner").unwrap();
    assert_eq!(marks(&again.project_id), [true, true, true]);
}
