use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_store::Store;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Barrier;

const PROCESSES: usize = 8;

fn together<T: Send>(run: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let barrier = Barrier::new(PROCESSES);
    std::thread::scope(|scope| {
        let all: Vec<_> = (0..PROCESSES)
            .map(|i| {
                let (barrier, run) = (&barrier, &run);
                scope.spawn(move || {
                    barrier.wait();
                    run(i)
                })
            })
            .collect();
        all.into_iter().map(|h| h.join().unwrap()).collect()
    })
}

fn stores(path: &Path) -> Vec<Store> {
    (0..PROCESSES).map(|_| Store::open(path).unwrap()).collect()
}

fn doc(uri: String, text: &str) -> SourceDoc {
    SourceDoc {
        uri,
        title: "t".into(),
        kind: DocKind::Text,
        language: None,
        text: text.into(),
    }
}

#[test]
fn processes_that_open_one_new_database_together_all_succeed() {
    for _ in 0..10 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lumen.db");
        for opened in together(|_| Store::open(&path).map(|_| ())) {
            opened.unwrap();
        }
    }
}

#[test]
fn processes_that_create_the_same_things_together_share_them() {
    for _ in 0..10 {
        let dir = tempfile::tempdir().unwrap();
        let stores = stores(&dir.path().join("lumen.db"));
        let collections: HashSet<String> = together(|i| {
            stores[i]
                .create_collection("docs", LlmPolicy::default())
                .unwrap()
                .id
        })
        .into_iter()
        .collect();
        assert_eq!(collections.len(), 1);
        let collection = collections.into_iter().next().unwrap();
        let indexes = together(|i| {
            stores[i]
                .find_or_create_index(&collection, "c", "e", "flat", 4, &serde_json::json!({}))
                .unwrap()
        });
        assert_eq!(indexes.iter().filter(|(_, created)| *created).count(), 1);
        assert!(indexes.iter().all(|(index, _)| index.id == indexes[0].0.id));
        let jobs = together(|i| {
            stores[i]
                .create_job("ingest", Some(&collection), Some("key"))
                .unwrap()
        });
        assert_eq!(jobs.iter().filter(|(_, created)| *created).count(), 1);
        assert!(jobs.iter().all(|(job, _)| job.id == jobs[0].0.id));
        let versions: HashSet<_> =
            together(|i| stores[i].save_prompt("p", "body").unwrap().version)
                .into_iter()
                .collect();
        assert_eq!(versions.len(), 1);
    }
}

#[test]
fn processes_that_write_documents_together_wait_instead_of_failing() {
    let dir = tempfile::tempdir().unwrap();
    let stores = stores(&dir.path().join("lumen.db"));
    let collection = stores[0]
        .create_collection("docs", LlmPolicy::default())
        .unwrap()
        .id;
    let failures: Vec<String> = together(|i| {
        let mut failed = Vec::new();
        for n in 0..60 {
            let uri = format!("{i}/{}", n % 20);
            if let Err(e) = stores[i].upsert_document(&collection, &doc(uri, &format!("v{n}"))) {
                failed.push(e.to_string());
            }
        }
        failed
    })
    .concat();
    assert_eq!(failures, Vec::<String>::new());
}
