use std::path::PathBuf;

use lumen_core::crash;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lumen-crash-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn reports(dir: &std::path::Path) -> Vec<String> {
    let mut paths: Vec<_> = std::fs::read_dir(dir.join(crash::FOLDER))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect()
}

#[test]
fn a_panic_leaves_a_report_that_holds_none_of_its_words() {
    let dir = folder("panic");
    crash::record_panics(&dir, "lumen");
    let ended = std::thread::Builder::new()
        .name("answering".into())
        .spawn(|| panic!("MARKED-DOCUMENT MARKED-QUESTION lmn_MARKEDKEY"))
        .unwrap()
        .join();
    assert!(ended.is_err());
    let found = reports(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(!found[0].contains("MARKED"), "{}", found[0]);
    assert!(found[0].starts_with("program: lumen\n"), "{}", found[0]);
    assert!(
        found[0].contains("what: panic at lumen-core/tests/crash.rs:")
            || found[0].contains("what: panic at tests/crash.rs:"),
        "{}",
        found[0]
    );
}

#[test]
fn only_the_newest_reports_are_kept() {
    let dir = folder("kept");
    for number in 0..25 {
        crash::write(&dir, "lumen", &format!("stop {number}")).unwrap();
    }
    let found = reports(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(found.len(), 20);
    assert!(found[0].ends_with("what: stop 5\n"), "{}", found[0]);
    assert!(found[19].ends_with("what: stop 24\n"), "{}", found[19]);
}
