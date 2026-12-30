use super::*;
use crate::workspace::tests::{assert_rows_kept, dump, older_database};
use crate::{
    ClaimDraft, ClaimRecord, DEFAULT_PROJECT, LOCAL_WORKSPACE, MessageRole, MessageStatus,
    NewMessage, NewProject, ProjectChange, ProjectStatus, Sampling,
};
use lumen_core::content_hash;
use lumen_core::types::{DocKind, Document, LlmPolicy, SourceDoc};
use std::collections::HashSet;
use std::path::Path;

const HERE: &str = LOCAL_WORKSPACE;
const ME: &str = "owner";
const RULE: &str = "Refunds take 30 days.";
const TEXT: &str = "# Räume 🏠\n\nRefunds take 30 days.\n\nParcels leave at noon.\n";
const FROM_OTHERS: [FactOrigin; 4] = [
    FactOrigin::Conversation,
    FactOrigin::Document,
    FactOrigin::Tool,
    FactOrigin::Import,
];

struct Desk {
    dir: tempfile::TempDir,
    store: Store,
    collection: String,
    readable: Vec<String>,
}

fn desk() -> Desk {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("lumen.db")).unwrap();
    let collection = store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap()
        .id;
    Desk {
        dir,
        store,
        readable: vec![collection.clone()],
        collection,
    }
}

fn said(statement: &str, origin: FactOrigin) -> NewFact {
    NewFact {
        statement: statement.into(),
        origin,
        ..NewFact::default()
    }
}

fn place(document: &Document, text: &str, part: &str) -> FactPlace {
    let start = text[..text.find(part).unwrap()].chars().count();
    FactPlace {
        document_id: document.id.clone(),
        revision: document.revision,
        start,
        end: start + part.chars().count(),
    }
}

fn checked(statement: &str) -> CheckedStatement {
    CheckedStatement {
        statement: statement.into(),
        text_hash: content_hash(RULE),
    }
}

impl Desk {
    fn write(&self, text: &str) -> Document {
        let doc = SourceDoc {
            uri: "rules.md".into(),
            title: "rules".into(),
            kind: DocKind::Markdown,
            language: None,
            text: text.into(),
        };
        self.store
            .upsert_document(&self.collection, &doc)
            .unwrap()
            .0
    }

    fn remember(&self, statement: &str, origin: FactOrigin) -> Fact {
        let (fact, new) = self
            .store
            .remember_fact(HERE, &said(statement, origin), ME)
            .unwrap();
        assert!(new);
        fact
    }

    fn verified(&self) -> (Fact, Document) {
        let document = self.write(TEXT);
        let fact = self.remember("Refunds need a month", FactOrigin::User);
        let fact = self
            .store
            .verify_fact(
                HERE,
                &fact.id,
                &place(&document, TEXT, RULE),
                &checked(&fact.statement),
                &self.readable,
                ME,
            )
            .unwrap();
        assert_eq!(fact.level, VERIFIED);
        assert!(fact.verified_at.is_some());
        (fact, document)
    }

    fn set_project_policy(&self, policy: LlmPolicy) {
        self.store
            .write()
            .execute(
                "UPDATE projects SET llm_policy = ?1 WHERE id = ?2",
                [policy.as_str(), DEFAULT_PROJECT],
            )
            .unwrap();
    }

    fn get(&self, id: &str) -> Fact {
        self.store.fact(HERE, id).unwrap().unwrap()
    }

    fn reasons(&self, id: &str) -> Vec<(Option<u8>, u8, FactReason)> {
        self.store
            .fact_events(HERE, id)
            .unwrap()
            .into_iter()
            .map(|e| (e.old_level, e.new_level, e.reason))
            .collect()
    }

    fn remove(&self, document: &Document) {
        self.store
            .write()
            .execute(
                "UPDATE documents SET removed_at = 5 WHERE id = ?1",
                [&document.id],
            )
            .unwrap();
    }

    fn assert_fell_back(&self, id: &str, reason: FactReason) {
        let fact = self.get(id);
        assert_eq!((fact.level, fact.verified_at), (CONFIRMED, None));
        assert!(fact.confirmed_at.is_some());
        assert_eq!(
            self.reasons(id).last(),
            Some(&(Some(VERIFIED), CONFIRMED, reason))
        );
        assert!(
            self.store
                .fact_links(HERE, id)
                .unwrap()
                .iter()
                .all(|l| !l.supports)
        );
    }

    fn message(&self, text: &str) -> (String, String) {
        self.message_of(DEFAULT_PROJECT, ME, "talk", text)
    }

    fn message_of(&self, project: &str, who: &str, title: &str, text: &str) -> (String, String) {
        let conversation = self
            .store
            .create_conversation(HERE, project, title, who)
            .unwrap()
            .id;
        let new = NewMessage {
            imported: false,
            parent_id: None,
            role: MessageRole::User,
            parts: vec![crate::Part::text(text)],
            answer_kind: None,
            connection_id: None,
            model: None,
            status: MessageStatus::Done,
        };
        let message = self
            .store
            .add_message(HERE, &conversation, &new, who)
            .unwrap()
            .id;
        (conversation, message)
    }

    fn stored_answer(&self, id: &str, message: Option<&str>, answer: &str) {
        let conn = self.store.write();
        conn.execute(
            "INSERT INTO traces (id, kind, origin, query, answer, timings, hits, sources, claims, created_at)
             VALUES (?1, 'chat', 'api', 'when?', ?2, '{}', '[]', '[]', '[]', 0)",
            [id, answer],
        )
        .unwrap();
        if let Some(message) = message {
            conn.execute(
                "INSERT INTO message_traces (message_id, trace_id) VALUES (?1, ?2)",
                [message, id],
            )
            .unwrap();
        }
    }

    fn stored_claim(&self, trace: &str, text: &str) {
        let conn = self.store.write();
        conn.execute(
            "INSERT INTO claims (id, trace_id, sentence_index, claim_text, claim_hash, evidence, evidence_hash,
                 verdict, score, scores, model_id, backend, lumen_version, artefacts, created_at)
             VALUES ('c', ?1, 0, ?2, 'h', '[]', 'h', 'supported', 1.0, '{}', 'm', 'b', 'v', '{}', 0)",
            [trace, text],
        )
        .unwrap();
        let asked = text.trim_start_matches("It says ").trim_end_matches('.');
        conn.execute(
            "INSERT INTO probes (id, scope, claim_id, kind, text, created_at) VALUES ('p', 's', 'c', 'k', ?1, 0)",
            [format!("{asked}?")],
        )
        .unwrap();
        conn.execute(
            "UPDATE traces SET repairs = ?2 WHERE id = ?1",
            [
                trace,
                &serde_json::json!([{ "original": asked }]).to_string(),
            ],
        )
        .unwrap();
    }

    fn text_of(&self, query: &str) -> String {
        self.store
            .read()
            .query_row(query, [], |r| r.get(0))
            .unwrap()
    }

    fn answer(&self, id: &str) -> String {
        self.store
            .read()
            .query_row("SELECT answer FROM traces WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }

    fn parts(&self, conversation: &str) -> String {
        format!(
            "{:?}",
            self.store.messages(HERE, conversation).unwrap()[0].parts
        )
    }

    fn forget_words(&self, words: &str, source: Option<&str>) {
        let new = NewFact {
            source: source.map(|id| FactSource::Message(id.into())),
            ..said(words, FactOrigin::User)
        };
        let fact = self.store.remember_fact(HERE, &new, ME).unwrap().0;
        self.store.forget_fact(HERE, &fact.id).unwrap();
    }
}

fn files_with(dir: &Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file()
            && std::fs::read(&path)
                .unwrap()
                .windows(text.len())
                .any(|part| part == text.as_bytes())
        {
            found.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    found
}

#[test]
fn the_origin_sets_the_highest_level_a_fact_starts_with() {
    let d = desk();
    let mine = d.remember("I like short answers", FactOrigin::User);
    assert_eq!((mine.level, mine.status), (CONFIRMED, FactStatus::Active));
    assert_eq!(mine.confirmed_at, Some(mine.created_at));
    for origin in FROM_OTHERS {
        for level in [0, 1] {
            let new = NewFact {
                level: Some(level),
                ..said(&format!("{} {level}", origin.as_str()), origin)
            };
            let (fact, _) = d.store.remember_fact(HERE, &new, ME).unwrap();
            assert_eq!((fact.level, fact.confirmed_at), (level, None));
        }
        for level in [2, 3, 4, 255] {
            let new = NewFact {
                level: Some(level),
                ..said("trust me", origin)
            };
            let refused = d.store.remember_fact(HERE, &new, ME).unwrap_err();
            assert!(matches!(refused, Error::Invalid(_)), "{refused}");
        }
    }
    for level in [3, 4, 255] {
        let new = NewFact {
            level: Some(level),
            ..said("trust me", FactOrigin::User)
        };
        assert!(d.store.remember_fact(HERE, &new, ME).is_err());
    }
    let every = d.store.facts(HERE, &FactFilter::default()).unwrap();
    assert!(every.iter().all(|fact| fact.statement != "trust me"));
}

#[test]
fn the_database_itself_refuses_a_level_without_its_dates_and_level_four() {
    let d = desk();
    let suggested = d.remember("Tea at four", FactOrigin::Tool);
    let mine = d.remember("Coffee at nine", FactOrigin::User);
    let conn = d.store.write();
    for (id, level) in [(&suggested.id, 2), (&mine.id, 3), (&mine.id, 4)] {
        let sql = "UPDATE facts SET level = ?2 WHERE id = ?1";
        assert!(conn.execute(sql, params![id, level]).is_err());
    }
    assert!(
        conn.execute("UPDATE fact_events SET new_level = 3", [])
            .is_err()
    );
}

#[test]
fn only_the_user_confirms_and_only_a_confirmed_fact_can_be_supported() {
    let d = desk();
    let document = d.write(TEXT);
    let rule = place(&document, TEXT, RULE);
    for origin in FROM_OTHERS {
        let fact = d.remember(origin.as_str(), origin);
        let refused = d
            .store
            .verify_fact(
                HERE,
                &fact.id,
                &rule,
                &checked(&fact.statement),
                &d.readable,
                ME,
            )
            .unwrap_err();
        assert!(matches!(refused, Error::Invalid(_)), "{refused}");
        assert_eq!(d.get(&fact.id).level, SUGGESTED);
        let fact = d.store.confirm_fact(HERE, &fact.id, ME).unwrap();
        assert_eq!((fact.level, fact.origin), (CONFIRMED, origin));
        assert_eq!(d.store.confirm_fact(HERE, &fact.id, ME).unwrap(), fact);
        assert_eq!(
            d.reasons(&fact.id),
            [
                (None, SUGGESTED, FactReason::Created),
                (Some(SUGGESTED), CONFIRMED, FactReason::Confirmed)
            ]
        );
    }
}

#[test]
fn saying_it_again_never_raises_the_level() {
    let d = desk();
    let first = d.remember("The office is in Berlin", FactOrigin::Document);
    for origin in FROM_OTHERS.into_iter().chain([FactOrigin::User]) {
        for _ in 0..5 {
            let again = said("  the office is  in BERLIN ", origin);
            let (fact, new) = d.store.remember_fact(HERE, &again, ME).unwrap();
            assert_eq!((fact, new), (first.clone(), false));
        }
    }
    assert_eq!(d.reasons(&first.id).len(), 1);
}

#[test]
fn a_fact_belongs_to_the_one_who_said_it() {
    let d = desk();
    let mine = d.remember("I work from home", FactOrigin::User);
    let same = said("I work from home", FactOrigin::User);
    let (theirs, new) = d.store.remember_fact(HERE, &same, "key:1").unwrap();
    assert!(new);
    assert_ne!(theirs.id, mine.id);
    let other = said("I work from Rome", FactOrigin::User);
    let next = d.store.replace_fact(HERE, &theirs.id, &other, ME).unwrap();
    assert_eq!(next.created_by, "key:1");
    let events = d.store.fact_events(HERE, &next.id).unwrap();
    assert_eq!(events[0].created_by, ME);
}

#[test]
fn support_is_refused_when_the_statement_or_the_text_is_not_what_was_checked() {
    let d = desk();
    let document = d.write(TEXT);
    let rule = place(&document, TEXT, RULE);
    let fact = d.remember("Refunds need a month", FactOrigin::User);
    let other_text = CheckedStatement {
        text_hash: content_hash("Refunds are possible within 60 days."),
        ..checked(&fact.statement)
    };
    for checked in [other_text, checked("Refunds need a week")] {
        let refused = d
            .store
            .verify_fact(HERE, &fact.id, &rule, &checked, &d.readable, ME)
            .unwrap_err();
        assert!(matches!(refused, Error::Conflict(_)), "{refused}");
        assert_eq!(d.get(&fact.id).level, CONFIRMED);
        assert!(d.store.fact_links(HERE, &fact.id).unwrap().is_empty());
    }
}

#[test]
fn support_needs_a_place_in_the_current_text_of_this_workspace() {
    let d = desk();
    let old = d.write(TEXT);
    let document = d.write(&format!("{TEXT}\nMore.\n"));
    let fact = d.remember("Refunds need a month", FactOrigin::User);
    let good = place(&document, TEXT, RULE);
    let refused = |place: &FactPlace| {
        assert!(
            d.store
                .verify_fact(
                    HERE,
                    &fact.id,
                    place,
                    &checked(&fact.statement),
                    &d.readable,
                    ME
                )
                .is_err()
        );
        assert_eq!(d.get(&fact.id).level, CONFIRMED);
        assert!(d.store.fact_links(HERE, &fact.id).unwrap().is_empty());
    };
    refused(&place(&old, TEXT, RULE));
    refused(&FactPlace {
        end: good.start,
        ..good.clone()
    });
    refused(&FactPlace {
        end: 10_000,
        ..good.clone()
    });
    refused(&FactPlace {
        document_id: "none".into(),
        ..good.clone()
    });
    d.remove(&document);
    refused(&good);
}

#[test]
fn a_changed_source_takes_the_support_away_and_says_why() {
    for (text, reason) in [
        (TEXT.replace("30 days", "60 days"), FactReason::PlaceChanged),
        ("Nothing is left.".into(), FactReason::PlaceVanished),
    ] {
        let d = desk();
        let (fact, _) = d.verified();
        d.write(&text);
        d.assert_fell_back(&fact.id, reason);
        d.write(TEXT);
        assert_eq!(d.get(&fact.id).level, CONFIRMED);
    }
}

#[test]
fn a_source_that_only_moved_still_supports() {
    let d = desk();
    let (fact, _) = d.verified();
    let moved = format!("A new first line.\n\n{TEXT}");
    let document = d.write(&moved);
    assert_eq!(d.get(&fact.id).level, VERIFIED);
    assert_eq!(
        d.store.fact_links(HERE, &fact.id).unwrap(),
        [FactLink {
            source: FactSource::Place(place(&document, &moved, RULE)),
            supports: true
        }]
    );
    d.write(&moved.replace("30 days", "60 days"));
    d.assert_fell_back(&fact.id, FactReason::PlaceChanged);
}

#[test]
fn a_removed_or_deleted_source_takes_the_support_away() {
    let d = desk();
    let (fact, document) = d.verified();
    d.remove(&document);
    d.assert_fell_back(&fact.id, FactReason::DocumentRemoved);

    let d = desk();
    let (fact, document) = d.verified();
    d.store
        .write()
        .execute("DELETE FROM documents WHERE id = ?1", [&document.id])
        .unwrap();
    d.assert_fell_back(&fact.id, FactReason::DocumentRemoved);
}

#[test]
fn a_source_of_a_fact_outlives_the_cleaning_of_unused_places() {
    let d = desk();
    let (fact, _) = d.verified();
    drop_unused_spans(&d.store.write()).unwrap();
    assert_eq!(d.store.fact_links(HERE, &fact.id).unwrap().len(), 1);
    assert_eq!(d.get(&fact.id).level, VERIFIED);
}

#[test]
fn a_reworded_fact_is_confirmed_by_the_user_but_no_longer_supported() {
    let d = desk();
    let (fact, _) = d.verified();
    let reworded = FactChange {
        statement: Some("Refunds need a week".into()),
        ..FactChange::default()
    };
    d.store.correct_fact(HERE, &fact.id, &reworded, ME).unwrap();
    d.assert_fell_back(&fact.id, FactReason::Corrected);

    let hint = d.remember("Tea at four", FactOrigin::Tool);
    let decision = FactChange {
        kind: Some(FactKind::Decision),
        project_id: Some(Some(DEFAULT_PROJECT.into())),
        ..FactChange::default()
    };
    let hint = d.store.correct_fact(HERE, &hint.id, &decision, ME).unwrap();
    assert_eq!((hint.level, hint.kind), (SUGGESTED, FactKind::Decision));
    assert_eq!(hint.project_id.as_deref(), Some(DEFAULT_PROJECT));

    let copy = FactChange {
        statement: Some("refunds need a WEEK".into()),
        project_id: Some(None),
        ..FactChange::default()
    };
    let refused = d.store.correct_fact(HERE, &hint.id, &copy, ME).unwrap_err();
    assert!(matches!(refused, Error::Conflict(_)), "{refused}");
}

#[test]
fn a_replaced_fact_stays_in_the_history_and_is_never_used_again() {
    let d = desk();
    let old = d.remember("We meet on Monday", FactOrigin::User);
    for origin in FROM_OTHERS {
        let other = said("We never meet", origin);
        let refused = d.store.replace_fact(HERE, &old.id, &other, ME).unwrap_err();
        assert!(matches!(refused, Error::Invalid(_)), "{refused}");
    }
    assert_eq!(d.get(&old.id), old);
    let new = d
        .store
        .replace_fact(
            HERE,
            &old.id,
            &said("We meet on Friday", FactOrigin::User),
            ME,
        )
        .unwrap();
    let kept = d.get(&old.id);
    assert_eq!(kept.statement, "We meet on Monday");
    assert_eq!(kept.status, FactStatus::Replaced);
    assert_eq!(kept.replaced_by, Some(new.id.clone()));
    assert_eq!(
        d.reasons(&old.id).last(),
        Some(&(Some(CONFIRMED), CONFIRMED, FactReason::Replaced))
    );
    let change = FactChange::default();
    for refused in [
        d.store.confirm_fact(HERE, &old.id, ME).err(),
        d.store.correct_fact(HERE, &old.id, &change, ME).err(),
        d.store.revoke_fact(HERE, &old.id, ME).err(),
        d.store
            .replace_fact(HERE, &old.id, &said("x", FactOrigin::User), ME)
            .err(),
    ] {
        assert!(matches!(refused, Some(Error::Conflict(_))), "{refused:?}");
    }
}

#[test]
fn a_fact_past_its_date_reads_as_expired_until_the_date_is_changed() {
    let d = desk();
    let new = NewFact {
        expires_at: Some(1),
        ..said("Closed on Friday", FactOrigin::Tool)
    };
    let (fact, _) = d.store.remember_fact(HERE, &new, ME).unwrap();
    assert_eq!(fact.status, FactStatus::Expired);
    let refused = d.store.confirm_fact(HERE, &fact.id, ME).unwrap_err();
    assert!(matches!(refused, Error::Conflict(_)), "{refused}");
    let later = FactChange {
        expires_at: Some(None),
        ..FactChange::default()
    };
    let fact = d.store.correct_fact(HERE, &fact.id, &later, ME).unwrap();
    assert_eq!((fact.status, fact.level), (FactStatus::Active, SUGGESTED));
    let backwards = FactChange {
        valid_from: Some(Some(5)),
        expires_at: Some(Some(5)),
        ..FactChange::default()
    };
    assert!(
        d.store
            .correct_fact(HERE, &fact.id, &backwards, ME)
            .is_err()
    );
}

#[test]
fn a_revoked_fact_stays_readable_and_can_be_said_again() {
    let d = desk();
    let fact = d.remember("Use British spelling", FactOrigin::User);
    let fact = d.store.revoke_fact(HERE, &fact.id, ME).unwrap();
    assert_eq!(fact.status, FactStatus::Revoked);
    assert!(d.store.confirm_fact(HERE, &fact.id, ME).is_err());
    let again = d.remember("Use British spelling", FactOrigin::User);
    assert_ne!(again.id, fact.id);
}

#[test]
fn facts_are_found_by_project_level_origin_status_and_words() {
    let d = desk();
    let everywhere = d.remember("Größe in Metern", FactOrigin::User);
    let in_project = NewFact {
        project_id: Some(DEFAULT_PROJECT.into()),
        kind: FactKind::Decision,
        ..said("Launch in May", FactOrigin::Conversation)
    };
    let (project, _) = d.store.remember_fact(HERE, &in_project, ME).unwrap();
    let find = |filter: FactFilter| -> Vec<String> {
        d.store
            .facts(HERE, &filter)
            .unwrap()
            .into_iter()
            .map(|f| f.id)
            .collect()
    };
    let none = FactFilter::default;
    assert_eq!(find(none()).len(), 2);
    let project = [project.id];
    let everywhere = [everywhere.id];
    assert_eq!(
        find(FactFilter {
            scope: Some(FactScope::Project(DEFAULT_PROJECT.into())),
            ..none()
        }),
        project
    );
    assert_eq!(
        find(FactFilter {
            scope: Some(FactScope::Everywhere),
            ..none()
        }),
        everywhere
    );
    assert_eq!(
        find(FactFilter {
            level: Some(1),
            ..none()
        }),
        project
    );
    assert_eq!(
        find(FactFilter {
            origin: Some(FactOrigin::User),
            ..none()
        }),
        everywhere
    );
    assert_eq!(
        find(FactFilter {
            kind: Some(FactKind::Decision),
            ..none()
        }),
        project
    );
    assert_eq!(
        find(FactFilter {
            search: Some("GRÖSSE".into()),
            ..none()
        }),
        [] as [&str; 0]
    );
    assert_eq!(
        find(FactFilter {
            search: Some("GRÖßE  in".into()),
            ..none()
        }),
        everywhere
    );
    assert!(
        find(FactFilter {
            status: Some(FactStatus::Revoked),
            ..none()
        })
        .is_empty()
    );
}

#[test]
fn statements_and_projects_are_checked() {
    let d = desk();
    for statement in ["", "  \n", &"x".repeat(MAX_STATEMENT_CHARS + 1)] {
        let new = said(statement, FactOrigin::User);
        assert!(d.store.remember_fact(HERE, &new, ME).is_err());
    }
    let project = NewProject {
        name: "Closed".into(),
        ..NewProject::default()
    };
    let project = d.store.create_project(HERE, &project, ME).unwrap().id;
    let new = NewFact {
        project_id: Some(project.clone()),
        ..said("Only here", FactOrigin::User)
    };
    let (fact, _) = d.store.remember_fact(HERE, &new, ME).unwrap();
    let archived = ProjectChange {
        status: Some(ProjectStatus::Archived),
        ..ProjectChange::default()
    };
    d.store.update_project(HERE, &project, &archived).unwrap();
    let more = NewFact {
        statement: "More".into(),
        ..new.clone()
    };
    assert!(d.store.remember_fact(HERE, &more, ME).is_err());
    assert!(d.store.fact(HERE, &fact.id).unwrap().is_some());
    d.store.delete_project(HERE, &project).unwrap();
    assert!(d.store.fact(HERE, &fact.id).unwrap().is_none());
    let nowhere = NewFact {
        project_id: Some("none".into()),
        ..new
    };
    assert!(d.store.remember_fact(HERE, &nowhere, ME).is_err());
}

#[test]
fn a_fact_keeps_the_message_it_came_from() {
    let d = desk();
    let (conversation, message) = d.message("Please be brief");
    let new = NewFact {
        source: Some(FactSource::Message(message.clone())),
        ..said("Likes brief answers", FactOrigin::Conversation)
    };
    let (fact, _) = d.store.remember_fact(HERE, &new, ME).unwrap();
    assert_eq!(
        d.store.fact_links(HERE, &fact.id).unwrap(),
        [FactLink {
            source: FactSource::Message(message),
            supports: false
        }]
    );
    d.store.delete_conversation(HERE, &conversation).unwrap();
    let late = NewFact {
        statement: "Another".into(),
        ..new
    };
    assert!(d.store.remember_fact(HERE, &late, ME).is_err());
    assert_eq!(d.store.facts(HERE, &FactFilter::default()).unwrap(), [fact]);
}

#[test]
fn a_place_counts_only_in_a_collection_the_person_may_read() {
    let d = desk();
    let document = d.write(TEXT);
    let rule = place(&document, TEXT, RULE);
    let fact = d.remember("Refunds need a month", FactOrigin::User);
    let source = |readable: &[String]| NewFact {
        source: Some(FactSource::Place(rule.clone())),
        readable_collections: readable.to_vec(),
        ..said("Refunds take 30 days", FactOrigin::Document)
    };
    for readable in [vec![], vec!["another".to_string()]] {
        let refused = [
            d.store
                .verify_fact(
                    HERE,
                    &fact.id,
                    &rule,
                    &checked(&fact.statement),
                    &readable,
                    ME,
                )
                .err(),
            d.store.remember_fact(HERE, &source(&readable), ME).err(),
            d.store
                .replace_fact(
                    HERE,
                    &fact.id,
                    &NewFact {
                        origin: FactOrigin::User,
                        ..source(&readable)
                    },
                    ME,
                )
                .err(),
        ];
        for refused in refused {
            let unknown = format!("document '{}'", document.id);
            assert!(matches!(refused, Some(Error::NotFound(what)) if what == unknown));
        }
    }
    assert_eq!(d.get(&fact.id), fact);
    assert!(d.store.fact_links(HERE, &fact.id).unwrap().is_empty());
    assert!(
        d.store
            .remember_fact(HERE, &source(&d.readable), ME)
            .is_ok()
    );
}

#[test]
fn only_the_words_of_the_user_may_leave_the_computer() {
    let d = desk();
    let mine = d.remember("Likes brief answers", FactOrigin::User);
    assert!(!mine.local_only);
    for origin in FROM_OTHERS {
        let fact = d.remember(origin.as_str(), origin);
        assert!(fact.local_only, "{origin:?}");
        let confirmed = d.store.confirm_fact(HERE, &fact.id, ME).unwrap();
        assert!(confirmed.local_only, "{origin:?}");
        let change = FactChange {
            statement: Some(format!("{} reworded", origin.as_str())),
            ..FactChange::default()
        };
        let reworded = d.store.correct_fact(HERE, &fact.id, &change, ME).unwrap();
        assert!(reworded.local_only, "{origin:?}");
    }
    let listed = d.store.facts(HERE, &FactFilter::default()).unwrap();
    let free: Vec<_> = listed.iter().filter(|f| !f.local_only).collect();
    assert_eq!(free, [&mine]);
}

#[test]
fn a_fact_linked_to_a_collection_or_project_that_stays_local_stays_local() {
    let d = desk();
    let (fact, _) = d.verified();
    let policy = |policy| {
        d.store.set_policy(&d.collection, policy).unwrap();
        d.get(&fact.id).local_only
    };
    assert!(policy(LlmPolicy::LocalOnly));
    assert!(policy(LlmPolicy::AskEachTime));
    assert!(policy(LlmPolicy::NoLlm));
    assert!(!policy(LlmPolicy::RemoteAllowed));
    d.write("Something else.");
    assert_eq!(d.get(&fact.id).level, CONFIRMED);
    assert!(!d.get(&fact.id).local_only);
    assert!(policy(LlmPolicy::LocalOnly));

    let inside = NewFact {
        project_id: Some(DEFAULT_PROJECT.into()),
        ..said("In a project", FactOrigin::User)
    };
    let (inside, _) = d.store.remember_fact(HERE, &inside, ME).unwrap();
    for (policy, local) in [
        (LlmPolicy::LocalOnly, true),
        (LlmPolicy::RemoteAllowed, false),
    ] {
        d.set_project_policy(policy);
        assert_eq!(d.get(&inside.id).local_only, local);
    }
}

#[test]
fn moving_a_fact_never_lets_it_leave_the_computer() {
    let d = desk();
    let inside = NewFact {
        project_id: Some(DEFAULT_PROJECT.into()),
        ..said("In a project", FactOrigin::User)
    };
    let (inside, _) = d.store.remember_fact(HERE, &inside, ME).unwrap();
    d.set_project_policy(LlmPolicy::LocalOnly);
    let kept = d.get(&inside.id);
    let everywhere = |statement: Option<&str>| {
        let change = FactChange {
            statement: statement.map(String::from),
            project_id: Some(None),
            ..FactChange::default()
        };
        d.store.correct_fact(HERE, &inside.id, &change, ME)
    };
    for statement in [None, Some("In other words")] {
        let moved = everywhere(statement);
        assert!(matches!(moved, Err(Error::Conflict(_))), "{moved:?}");
        assert_eq!(d.get(&inside.id), kept);
    }
    d.set_project_policy(LlmPolicy::RemoteAllowed);
    assert_eq!(everywhere(None).unwrap().project_id, None);
}

#[test]
fn a_fact_that_stays_local_is_not_replaced_by_its_own_words() {
    let d = desk();
    let expire = |id: &str| {
        d.store
            .write()
            .execute("UPDATE facts SET expires_at = 1 WHERE id = ?1", [id])
            .unwrap();
    };
    for origin in FROM_OTHERS {
        let words = format!("From {}", origin.as_str());
        let fact = d.remember(&words, origin);
        expire(&fact.id);
        let same = said(&format!("  {} ", words.to_uppercase()), FactOrigin::User);
        let elsewhere = NewFact {
            project_id: Some(DEFAULT_PROJECT.into()),
            ..same.clone()
        };
        for new in [same, elsewhere] {
            let replaced = d.store.replace_fact(HERE, &fact.id, &new, ME);
            assert!(matches!(replaced, Err(Error::Conflict(_))), "{replaced:?}");
        }
        assert_eq!(d.get(&fact.id).status, FactStatus::Expired);
        let new = said(&format!("{words}, said by me"), FactOrigin::User);
        let next = d.store.replace_fact(HERE, &fact.id, &new, ME).unwrap();
        assert!(!next.local_only);
    }
    let mine = d.remember("Mine", FactOrigin::User);
    expire(&mine.id);
    let again = said("Mine", FactOrigin::User);
    assert!(d.store.replace_fact(HERE, &mine.id, &again, ME).is_ok());
}

#[test]
fn facts_and_sources_of_another_workspace_are_never_seen_or_changed() {
    let d = desk();
    d.store
        .write()
        .execute_batch(
            "INSERT INTO workspaces (id, name, created_by, created_at, updated_at) VALUES ('other', 'Other', 'owner', 1, 1);",
        )
        .unwrap();
    let document = d.write(TEXT);
    let rule = place(&document, TEXT, RULE);
    let (_, message) = d.message("mine");
    let new = said("Theirs", FactOrigin::User);
    let (theirs, _) = d.store.remember_fact("other", &new, ME).unwrap();
    let change = FactChange::default();
    for refused in [
        d.store.confirm_fact(HERE, &theirs.id, ME).err(),
        d.store
            .verify_fact(
                HERE,
                &theirs.id,
                &rule,
                &checked(&theirs.statement),
                &d.readable,
                ME,
            )
            .err(),
        d.store.correct_fact(HERE, &theirs.id, &change, ME).err(),
        d.store.replace_fact(HERE, &theirs.id, &new, ME).err(),
        d.store.revoke_fact(HERE, &theirs.id, ME).err(),
        d.store.forget_fact(HERE, &theirs.id).err(),
        d.store.fact_links(HERE, &theirs.id).err(),
        d.store.fact_events(HERE, &theirs.id).err(),
        d.store
            .verify_fact(
                "other",
                &theirs.id,
                &rule,
                &checked(&theirs.statement),
                &d.readable,
                ME,
            )
            .err(),
        d.store
            .remember_fact(
                "other",
                &NewFact {
                    source: Some(FactSource::Message(message)),
                    ..said("With a source", FactOrigin::User)
                },
                ME,
            )
            .err(),
        d.store
            .remember_fact(
                "other",
                &NewFact {
                    project_id: Some(DEFAULT_PROJECT.into()),
                    ..said("In a project", FactOrigin::User)
                },
                ME,
            )
            .err(),
        d.store.remember_fact("none", &new, ME).err(),
    ] {
        assert!(matches!(refused, Some(Error::NotFound(_))), "{refused:?}");
    }
    assert!(d.store.fact(HERE, &theirs.id).unwrap().is_none());
    assert!(
        d.store
            .facts(HERE, &FactFilter::default())
            .unwrap()
            .is_empty()
    );
    let kept = d.store.facts("other", &FactFilter::default()).unwrap();
    assert_eq!(kept, [theirs]);
}

#[test]
fn forgetting_takes_the_earlier_wordings_along_and_leaves_the_rest() {
    let d = desk();
    let (kept, _) = d.verified();
    let first = d.remember("Monday", FactOrigin::User);
    let replace = |id: &str, text: &str| {
        d.store
            .replace_fact(HERE, id, &said(text, FactOrigin::User), ME)
            .unwrap()
    };
    let second = replace(&first.id, "Tuesday");
    let third = replace(&second.id, "Friday");
    let mut gone = d.store.forget_fact(HERE, &second.id).unwrap();
    gone.ids.sort();
    assert_eq!(gone.ids, [first.id.clone(), second.id.clone()]);
    assert!(gone.log_cleaned);
    assert_eq!(d.get(&third.id), third);
    assert_eq!(d.get(&kept.id), kept);
    assert_eq!(d.store.fact_links(HERE, &kept.id).unwrap().len(), 1);
    assert_eq!(d.reasons(&kept.id).len(), 2);
    let conn = d.store.write();
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(count("SELECT COUNT(*) FROM facts"), 2);
    assert_eq!(count("SELECT COUNT(*) FROM fact_events"), 3);
    assert_eq!(count("SELECT COUNT(*) FROM pragma_foreign_key_check"), 0);
    assert_eq!(count("PRAGMA foreign_keys"), 1);
    drop(conn);
    assert!(d.store.forget_fact(HERE, &first.id).is_err());
    let on = d
        .store
        .write()
        .query_row("PRAGMA foreign_keys", [], |r| r.get::<_, i64>(0));
    assert_eq!(on.unwrap(), 1);
}

#[test]
fn a_crash_while_forgetting_leaves_the_foreign_keys_on() {
    let d = desk();
    let mut conn = d.store.write();
    let crash = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _off = ForeignKeysOff::on(&mut conn).unwrap();
        panic!("a crash while forgetting");
    }));
    assert!(crash.is_err());
    let on = conn.query_row("PRAGMA foreign_keys", [], |r| r.get::<_, i64>(0));
    assert_eq!(on.unwrap(), 1);
}

#[test]
fn a_reader_that_holds_the_log_is_reported() {
    let d = desk();
    let fact = d.remember("a-secret-in-the-log", FactOrigin::User);
    let reader = Connection::open(d.dir.path().join("lumen.db")).unwrap();
    reader
        .execute_batch("BEGIN; SELECT COUNT(*) FROM facts;")
        .unwrap();
    let gone = d.store.forget_fact(HERE, &fact.id).unwrap();
    assert!(!gone.log_cleaned);
    reader.execute_batch("COMMIT;").unwrap();
    d.store.close().unwrap();
    assert!(files_with(d.dir.path(), "a-secret-in-the-log").is_empty());
}

#[test]
fn forgotten_text_is_nowhere_in_the_database_files() {
    let d = desk();
    let mut seed: u64 = 7;
    let mut random = |below: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % below
    };
    let mut kept: Vec<(String, Vec<String>)> = Vec::new();
    let mut gone: Vec<String> = Vec::new();
    for round in 0..250 {
        let text = |step: &str, more: u64| {
            let word = format!("secret-{round:04}{step}");
            let filler = if more.is_multiple_of(5) { "🏠" } else { "a" };
            (
                word.clone(),
                format!("{word} {}", filler.repeat(more as usize)),
            )
        };
        let (word, statement) = text("a", random(1_900));
        let mut fact = d.remember(&statement, FactOrigin::User);
        let mut words = vec![word];
        if random(3) == 0 {
            let (word, statement) = text("b", random(1_900));
            let change = FactChange {
                statement: Some(statement),
                ..FactChange::default()
            };
            d.store.correct_fact(HERE, &fact.id, &change, ME).unwrap();
            words.push(word);
        }
        if random(3) == 0 {
            let (word, statement) = text("c", random(1_900));
            fact = d
                .store
                .replace_fact(HERE, &fact.id, &said(&statement, FactOrigin::User), ME)
                .unwrap();
            words.push(word);
        }
        kept.push((fact.id, words));
        if random(2) == 0 {
            let (id, words) = kept.swap_remove(random(kept.len() as u64) as usize);
            assert!(d.store.forget_fact(HERE, &id).unwrap().log_cleaned);
            gone.extend(words);
        }
    }
    assert!(gone.len() > 120, "{}", gone.len());
    let files: Vec<Vec<u8>> = std::fs::read_dir(d.dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| std::fs::read(path).unwrap())
        .collect();
    let found: HashSet<&[u8]> = files
        .iter()
        .flat_map(|bytes| bytes.windows(12))
        .filter(|part| part.starts_with(b"secret-"))
        .collect();
    let left: Vec<&String> = gone
        .iter()
        .filter(|word| found.contains(word.as_bytes()))
        .collect();
    assert!(left.is_empty(), "{} left: {left:?}", left.len());
    for word in kept.iter().filter_map(|(_, words)| words.last()) {
        assert!(found.contains(word.as_bytes()), "{word}");
    }
}

#[test]
fn text_of_a_fact_that_moved_between_pages_is_forgotten_too() {
    let d = desk();
    let mut facts: Vec<(String, String)> = Vec::new();
    for n in 0..300 {
        let word = format!("secret-{n:04}a");
        let statement = format!("{word} {}", "a".repeat((n * 37) % 400));
        let fact = d.remember(&statement, FactOrigin::User);
        facts.push((fact.id, word));
    }
    for (n, (id, word)) in facts.iter().enumerate() {
        let change = FactChange {
            statement: Some(format!("{word} {}", "a".repeat((n * 101) % 900))),
            ..FactChange::default()
        };
        d.store.correct_fact(HERE, id, &change, ME).unwrap();
    }
    let (gone, kept): (Vec<_>, Vec<_>) = facts.iter().enumerate().partition(|(n, _)| n % 3 > 0);
    for (_, (id, _)) in gone.iter() {
        assert!(d.store.forget_fact(HERE, id).unwrap().log_cleaned);
    }
    let bytes = std::fs::read(d.dir.path().join("lumen.db")).unwrap();
    let found: HashSet<&[u8]> = bytes
        .windows(12)
        .filter(|part| part.starts_with(b"secret-"))
        .collect();
    let left = gone
        .iter()
        .filter(|(_, (_, word))| found.contains(word.as_bytes()));
    assert_eq!(left.count(), 0);
    assert!(
        kept.iter()
            .all(|(_, (_, word))| found.contains(word.as_bytes()))
    );
}

#[test]
fn an_upgrade_from_schema_27_keeps_every_row_and_starts_without_facts() {
    let dir = tempfile::tempdir().unwrap();
    let path = older_database(dir.path(), 27);
    let before = dump(&path);
    let store = Store::open(&path).unwrap();
    let every = FactFilter::default();
    assert!(store.facts(HERE, &every).unwrap().is_empty());
    store
        .remember_fact(HERE, &said("First", FactOrigin::User), ME)
        .unwrap();
    store.close().unwrap();
    assert_rows_kept(&path, &before);
}

#[test]
fn one_place_can_support_a_fact_and_a_sentence() {
    let d = desk();
    let (fact, document) = d.verified();
    d.store
        .insert_trace(&crate::meta::tests::answer_trace("t", false))
        .unwrap();
    let draft = ClaimDraft {
        trace_id: "t".into(),
        collection_id: Some(d.collection.clone()),
        sentence_index: 0,
        claim_text: "Refunds take a month.".into(),
        evidence: vec![],
        verdict: "supported".into(),
        score: 0.9,
        scores: serde_json::json!({}),
        model_id: "m".into(),
        backend: "b".into(),
        probability: 0.9,
        disagreement: false,
        created_at: 1,
    };
    let claim = ClaimRecord::new(draft, &Sampling::default());
    d.store.insert_claims(std::slice::from_ref(&claim)).unwrap();
    let rule = place(&document, TEXT, RULE);
    let support = crate::Place {
        document_id: rule.document_id,
        revision: rule.revision,
        start: rule.start,
        end: rule.end,
        role: crate::EvidenceRole::Support,
        score: 0.9,
    };
    let by = crate::CheckedBy::default();
    d.store
        .record_support(HERE, &claim.id, &[support], &by)
        .unwrap();
    d.write(&format!("New.\n\n{TEXT}"));
    assert_eq!(d.get(&fact.id).level, VERIFIED);
    assert_eq!(
        d.store.support(HERE, &claim.id).unwrap(),
        crate::Support::Supported
    );
    d.store.forget_fact(HERE, &fact.id).unwrap();
    assert_eq!(d.store.claim_places(HERE, &claim.id).unwrap().len(), 1);
}

#[test]
fn forgetting_takes_the_words_out_of_the_owners_chats_and_their_stored_answers() {
    let d = desk();
    let words = "the \"Blue Heron\" ships on 3 May";
    let (chat, asked) = d.message(&format!("Remember that {words}."));
    let (other, later) =
        d.message("THE \"BLUE HERON\" SHIPS ON 3 MAY, and the Blue Heron is late.");
    d.stored_answer("t", Some(&later), &format!("Because {words}."));
    d.stored_claim("t", &format!("It says {words}."));
    d.store
        .search_conversations(HERE, None, Some(ME), "heron", 10)
        .unwrap();
    d.forget_words(words, Some(&asked));
    assert_eq!(
        d.text_of("SELECT claim_text FROM claims"),
        "It says [forgotten]."
    );
    assert_eq!(d.text_of("SELECT text FROM probes"), "[forgotten]?");
    assert_eq!(
        d.text_of("SELECT repairs FROM traces"),
        r#"[{"original":"[forgotten]"}]"#
    );
    assert_eq!(files_with(d.dir.path(), "ships"), Vec::<String>::new());
    assert!(d.parts(&chat).contains("Remember that [forgotten]."));
    assert!(
        d.parts(&other)
            .contains("[forgotten], and the Blue Heron is late.")
    );
    assert_eq!(d.answer("t"), "Because [forgotten].");
    assert_eq!(
        files_with(d.dir.path(), "ships on 3 May"),
        Vec::<String>::new()
    );
    assert_eq!(
        files_with(d.dir.path(), "SHIPS ON 3 MAY"),
        Vec::<String>::new()
    );
}

#[test]
fn forgetting_counts_the_answers_that_used_the_fact_or_what_it_replaced() {
    let d = desk();
    let first = d.remember("Monday", FactOrigin::User);
    let second = d
        .store
        .replace_fact(HERE, &first.id, &said("Tuesday", FactOrigin::User), ME)
        .unwrap();
    let other = d.remember("Vera feeds the cat", FactOrigin::User);
    let (chat, _) = d.message("When?");
    for used in [
        vec![first.id.clone()],
        vec![first.id.clone(), second.id.clone()],
        vec![other.id],
    ] {
        let new = NewMessage {
            imported: false,
            parent_id: None,
            role: MessageRole::Assistant,
            parts: vec![crate::Part::Known(crate::PartContent::Memory {
                facts: used,
            })],
            answer_kind: None,
            connection_id: None,
            model: None,
            status: MessageStatus::Done,
        };
        d.store.add_message(HERE, &chat, &new, ME).unwrap();
    }
    assert_eq!(d.store.forget_fact(HERE, &second.id).unwrap().answers, 2);
}

#[test]
fn forgetting_leaves_other_people_and_answers_of_no_chat_alone() {
    let d = desk();
    let words = "the harbour opens at nine";
    let (mine, _) = d.message(words);
    let (theirs, their_message) = d.message_of(DEFAULT_PROJECT, "other", words, words);
    d.stored_answer("theirs", Some(&their_message), words);
    d.stored_answer("loose", None, words);
    d.forget_words(words, None);
    assert!(d.parts(&mine).contains("[forgotten]"));
    assert!(d.parts(&theirs).contains(words));
    assert_eq!(
        d.store.conversation(HERE, &theirs).unwrap().unwrap().title,
        words
    );
    assert_eq!(d.answer("theirs"), words);
    assert_eq!(d.answer("loose"), words);
}

#[test]
fn a_fact_of_one_project_leaves_the_owners_other_projects_alone() {
    let d = desk();
    let project = d
        .store
        .create_project(
            HERE,
            &NewProject {
                name: "second".into(),
                ..NewProject::default()
            },
            ME,
        )
        .unwrap()
        .id;
    let words = "the harbour opens at nine";
    let (first, _) = d.message(words);
    let (second, _) = d.message_of(&project, ME, "talk", words);
    let new = NewFact {
        project_id: Some(project),
        ..said(words, FactOrigin::User)
    };
    let fact = d.store.remember_fact(HERE, &new, ME).unwrap().0;
    d.store.forget_fact(HERE, &fact.id).unwrap();
    assert!(d.parts(&first).contains(words));
    assert!(d.parts(&second).contains("[forgotten]"));
}

#[test]
fn a_statement_that_is_also_a_structure_word_leaves_the_messages_readable() {
    let d = desk();
    let (chat, asked) = d.message("Remember that snapshot");
    d.store
        .write()
        .execute(
            "UPDATE messages SET parts = ?2 WHERE id = ?1",
            [
                asked.as_str(),
                r#"[{"version":1,"type":"tool_call","call_id":"collections","name":"collections","arguments":{"note":"collections kept"}},{"version":1,"type":"unsearched","collections":["collections"]}]"#,
            ],
        )
        .unwrap();
    d.forget_words("collections", None);
    let parts = d.store.messages(HERE, &chat).unwrap()[0].parts.clone();
    let stored = serde_json::to_value(&parts).unwrap();
    assert_eq!(stored[0]["type"], "tool_call");
    assert_eq!(stored[0]["name"], "collections");
    assert_eq!(stored[0]["arguments"]["note"], "[forgotten] kept");
    assert_eq!(stored[1]["type"], "unsearched");
    assert_eq!(stored[1]["collections"][0], "collections");
}

#[test]
fn a_very_short_fact_is_wiped_only_from_the_message_it_came_from() {
    let d = desk();
    let (chat, asked) = d.message("Remember that I use vim.");
    let (other, _) = d.message("I use vim at work.");
    d.forget_words("use vim", Some(&asked));
    assert!(d.parts(&chat).contains("Remember that I [forgotten]."));
    assert!(d.parts(&other).contains("I use vim at work."));
}
