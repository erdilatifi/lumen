use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use lumen_core::types::{Document, Verdict as Shown};

use super::*;
use crate::evidence::links::tests::*;
use crate::evidence::{Support, VerdictState};
use crate::{EvidenceRole, LOCAL_WORKSPACE};

const CHILD_DATABASE: &str = "LUMEN_TEST_OLDER_DATABASE";
const CHILD_STOP: &str = "LUMEN_TEST_OLDER_STOP";
const LINK_TABLES: [&str; 4] = ["spans", "claim_evidence", "verdict_state", "verdict_events"];

fn answers(desk: &Desk, doc: &Document, from: usize, n: usize) {
    let store = &desk.store;
    for i in from..from + n {
        let sentences = vec![
            sentence(0, Shown::Supported, vec![span(doc, TEXT, RULE)]),
            sentence(1, Shown::Unsupported, vec![span(doc, TEXT, NOON)]),
            sentence(2, Shown::Supported, vec![span(doc, TEXT, NOON)]),
        ];
        let (trace, claims) = answer(&format!("t{i:06}"), Some(&desk.collection), sentences);
        store.insert_trace(&trace).unwrap();
        store.insert_claims(&claims).unwrap();
    }
}

fn older(n: usize) -> (Desk, Document) {
    let desk = desk();
    let doc = write(&desk.store, &desk.collection, "a.md", TEXT);
    answers(&desk, &doc, 0, n);
    for table in LINK_TABLES {
        assert_eq!(count(&desk.store, table), 0, "{table}");
    }
    (desk, doc)
}

fn finish(store: &Store) -> usize {
    let mut batches = 1;
    while store.link_older_answers().unwrap().is_continue() {
        batches += 1;
    }
    batches
}

fn links(store: &Store) -> Vec<(String, String, i64, i64)> {
    let conn = store.read();
    let mut stmt = conn
        .prepare(
            "SELECT e.claim_id, v.state, s.start, s.\"end\" FROM claim_evidence e JOIN spans s ON s.id = e.span_id
             JOIN verdict_state v ON v.claim_id = e.claim_id ORDER BY 1, 3",
        )
        .unwrap();
    collect(
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap(),
    )
    .unwrap()
}

#[test]
fn older_answers_are_linked_a_thousand_at_a_time_and_only_once() {
    let (desk, doc) = older(OLDER_ANSWERS + 30);
    let s = &desk.store;
    assert!(s.link_older_answers().unwrap().is_continue());
    assert_eq!(count(s, "verdict_state"), 2 * OLDER_ANSWERS as i64);
    assert!(s.link_older_answers().unwrap().is_break());
    let n = 2 * (OLDER_ANSWERS as i64 + 30);
    let counts = [2, n, n, n];
    let found = links(s);
    for _ in 0..2 {
        assert_eq!(finish(s), 1);
        assert_eq!(LINK_TABLES.map(|t| count(s, t)), counts);
    }
    s.set_setting(LINKED_UP_TO, "").unwrap();
    assert_eq!(finish(s), 2);
    assert_eq!(LINK_TABLES.map(|t| count(s, t)), counts);
    assert_eq!(links(s), found);
    for claim in s.claims_for_trace("t000007").unwrap() {
        let expected = if claim.sentence_index == 1 {
            Support::Unknown
        } else {
            Support::Supported
        };
        assert_eq!(support(s, &claim), expected);
        for place in s.claim_places(LOCAL_WORKSPACE, &claim.id).unwrap() {
            assert_eq!(
                (place.document_id, place.role),
                (doc.id.clone(), EvidenceRole::Support)
            );
        }
    }
}

#[test]
fn an_older_answer_is_supported_only_when_its_documents_are_as_they_were() {
    let (desk, doc) = older(1);
    let s = &desk.store;
    let gone = write(s, &desk.collection, "b.md", TEXT);
    let lost = write(s, &desk.collection, "c.md", TEXT);
    let damaged = write(s, &desk.collection, "d.md", TEXT);
    for (id, document) in [("u1", &gone), ("u2", &lost), ("u3", &damaged)] {
        let sentences = vec![sentence(
            0,
            Shown::Supported,
            vec![span(document, TEXT, RULE)],
        )];
        let (trace, claims) = answer(id, Some(&desk.collection), sentences);
        s.insert_trace(&trace).unwrap();
        s.insert_claims(&claims).unwrap();
    }
    write(s, &desk.collection, "a.md", &TEXT.replace("noon", "dawn"));
    write(s, &desk.collection, "c.md", &TEXT.replace("noon", "dawn"));
    s.write()
        .execute_batch(&format!(
            "UPDATE documents SET removed_at = 5 WHERE id = '{}';
             DELETE FROM document_revisions WHERE document_id = '{}' AND revision = 1;
             UPDATE traces SET claims = 'broken' WHERE id = 'u3';",
            gone.id, lost.id
        ))
        .unwrap();
    assert_eq!(finish(s), 1);
    let first = |id: &str| s.claims_for_trace(id).unwrap().remove(0);
    for (id, expected) in [
        ("t000000", Support::NeedsCheck),
        ("u1", Support::NeedsCheck),
        ("u2", Support::Unknown),
        ("u3", Support::Unknown),
    ] {
        assert_eq!(support(s, &first(id)), expected, "{id}");
    }
    let place = &s
        .claim_places(LOCAL_WORKSPACE, &first("t000000").id)
        .unwrap()[0];
    assert_eq!((&place.document_id, place.revision), (&doc.id, 1));
}

#[test]
fn an_answer_that_already_has_a_state_keeps_it() {
    let (desk, doc) = older(0);
    let s = &desk.store;
    let sentences = vec![sentence(0, Shown::Supported, vec![span(&doc, TEXT, RULE)])];
    let (trace, claims) = answer("t", Some(&desk.collection), sentences);
    s.insert_trace_with_claims(&trace, &claims).unwrap();
    write(s, &desk.collection, "a.md", &TEXT.replace("30", "14"));
    write(s, &desk.collection, "a.md", TEXT);
    let before = s.verdict(LOCAL_WORKSPACE, &claims[0].id).unwrap().unwrap();
    assert_eq!(before.state, VerdictState::Dirty);
    finish(s);
    let after = s.verdict(LOCAL_WORKSPACE, &claims[0].id).unwrap().unwrap();
    assert_eq!(after, before);
}

#[test]
fn child_that_links_until_it_is_stopped() {
    let (Ok(path), Ok(stop)) = (std::env::var(CHILD_DATABASE), std::env::var(CHILD_STOP)) else {
        return;
    };
    let stop: usize = stop.parse().unwrap();
    let reached = Path::new(&path).with_extension("reached");
    let s = Store::open(Path::new(&path)).unwrap();
    let mut rows = 0;
    s.write()
        .update_hook(Some(move |_, _: &str, _: &str, _| {
            if rows == stop {
                std::fs::write(&reached, "").unwrap();
                std::thread::sleep(Duration::from_secs(60));
            }
            rows += 1;
        }))
        .unwrap();
    finish(&s);
}

fn killed_at(path: &Path, stop: usize) {
    let reached = path.with_extension("reached");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "evidence::older::tests::child_that_links_until_it_is_stopped",
        ])
        .env(CHILD_DATABASE, path)
        .env(CHILD_STOP, stop.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    while !reached.exists() {
        assert!(child.try_wait().unwrap().is_none(), "ended before {stop}");
        std::thread::sleep(Duration::from_millis(1));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    std::fs::remove_file(reached).unwrap();
}

#[test]
fn a_forced_stop_loses_no_answer_and_links_none_twice() {
    let n = 5 * IN_ONE_WRITE;
    let (whole, _) = older(n);
    finish(&whole.store);
    let (desk, _) = older(n);
    let mut done = 0;
    for stop in [0, 77, 130, 131] {
        killed_at(&desk.dir.path().join("lumen.db"), stop);
        let states = count(&desk.store, "verdict_state");
        assert_eq!(states % (2 * IN_ONE_WRITE as i64), 0, "stop {stop}");
        assert_eq!(states, count(&desk.store, "claim_evidence"));
        assert!(states >= done);
        done = states;
    }
    assert!(done > 0 && done < 2 * n as i64, "{done}");
    finish(&desk.store);
    assert_eq!(links(&desk.store), links(&whole.store));
    for table in LINK_TABLES {
        assert_eq!(
            count(&desk.store, table),
            count(&whole.store, table),
            "{table}"
        );
    }
}

#[test]
#[ignore = "a measurement, run it with --release --nocapture"]
fn other_writes_wait_this_long_while_older_answers_are_linked() {
    let desk = desk();
    let text: String = (0..5_000)
        .map(|i| format!("Room {i} opens at {} in the morning.\n", i % 24))
        .collect();
    let lines: Vec<&str> = text.lines().collect();
    let docs: Vec<Document> = (0..20)
        .map(|i| write(&desk.store, &desk.collection, &format!("{i}.md"), &text))
        .collect();
    let spans: Vec<_> = (0..500)
        .map(|i| span(&docs[i % 20], &text, lines[(i * 37) % lines.len()]))
        .collect();
    for i in 0..2_000 {
        let sentences = (0..5)
            .map(|k| {
                let evidence = (0..3)
                    .map(|e| spans[(i * 7 + k * 3 + e) % 500].clone())
                    .collect();
                sentence(k, Shown::Supported, evidence)
            })
            .collect();
        let (trace, claims) = answer(&format!("t{i:06}"), Some(&desk.collection), sentences);
        desk.store.insert_trace(&trace).unwrap();
        desk.store.insert_claims(&claims).unwrap();
    }
    let s = &desk.store;
    let mut waits = Vec::new();
    let started = Instant::now();
    std::thread::scope(|scope| {
        let linking = scope.spawn(|| finish(s));
        while !linking.is_finished() {
            let asked = Instant::now();
            s.set_setting("k", "v").unwrap();
            waits.push(asked.elapsed());
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let all = started.elapsed();
    waits.sort();
    println!(
        "2,000 answers in {all:?}; {} writes, median {:?}, 95 % under {:?}, slowest {:?}",
        waits.len(),
        waits[waits.len() / 2],
        waits[waits.len() * 95 / 100],
        waits[waits.len() - 1]
    );
}

#[test]
fn a_row_that_cannot_be_read_is_left_out_and_the_rest_is_linked() {
    let (desk, _) = older(4);
    let s = &desk.store;
    let damaged = write(s, &desk.collection, "b.md", TEXT);
    let sentences = vec![sentence(
        0,
        Shown::Supported,
        vec![span(&damaged, TEXT, RULE)],
    )];
    let (trace, claims) = answer("t000004", Some(&desk.collection), sentences);
    s.insert_trace(&trace).unwrap();
    s.insert_claims(&claims).unwrap();
    s.write()
        .execute_batch(&format!(
            "UPDATE claims SET claim_text = X'FF' WHERE trace_id = 't000000' AND sentence_index = 0;
             UPDATE claims SET evidence = CAST(X'FF' AS TEXT) WHERE trace_id = 't000001' AND sentence_index = 0;
             UPDATE traces SET claims = X'FF' WHERE id = 't000002';
             UPDATE documents SET text = CAST(X'FF' AS TEXT) WHERE id = '{}';",
            damaged.id
        ))
        .unwrap();
    assert_eq!(finish(s), 1);
    let linked: Vec<(String, usize)> = s
        .read()
        .prepare(
            "SELECT c.trace_id, c.sentence_index FROM verdict_state v JOIN claims c ON c.id = v.claim_id
             ORDER BY 1, 2",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let expected = [
        ("t000000", 2),
        ("t000001", 2),
        ("t000003", 0),
        ("t000003", 2),
    ];
    assert_eq!(linked, expected.map(|(id, i)| (id.to_string(), i)));
    assert_eq!(s.setting(LINKED_UP_TO).unwrap().unwrap(), "t000004");
}
