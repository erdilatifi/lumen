#![cfg(feature = "onnx")]

use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tagger")
}

fn refused(id: &str, root: &Path) -> String {
    match lumen_models::load_tagger(id, root) {
        Ok(_) => panic!("{id} loaded"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn spans_match_the_python_decoder() {
    let folder = fixtures();
    let tagger =
        lumen_models::load_tagger(&format!("onnx:{}", folder.display()), Path::new(".")).unwrap();
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(folder.join("parity.json")).unwrap())
            .unwrap();
    let mut seen = 0;
    for (i, case) in cases.iter().enumerate() {
        let text = case["text"].as_str().unwrap();
        let expected = case["spans"].as_array().unwrap();
        let found = tagger.tag(text).unwrap();
        assert_eq!(found.len(), expected.len(), "case {i}");
        for (got, want) in found.iter().zip(expected) {
            assert_eq!(
                (got.start as u64, got.end as u64, got.label.as_str()),
                (
                    want[0].as_u64().unwrap(),
                    want[1].as_u64().unwrap(),
                    want[3].as_str().unwrap()
                ),
                "case {i}"
            );
            assert!(
                (f64::from(got.score) - want[2].as_f64().unwrap()).abs() < 1e-6,
                "case {i}: {got:?}"
            );
            assert!(text.get(got.start..got.end).is_some(), "case {i}");
        }
        seen += found.len();
    }
    assert!(seen > 100);
}

#[test]
fn a_missing_or_altered_tagger_is_refused() {
    let root = tempfile::tempdir().unwrap();
    assert!(refused("absent", root.path()).contains("not installed"));
    assert!(refused("../up", root.path()).contains("tagger"));
    let folder = root.path().join("taggers/altered");
    std::fs::create_dir_all(&folder).unwrap();
    for name in ["model.onnx", "tokenizer.json", "config.json", "SHA256SUMS"] {
        std::fs::copy(fixtures().join(name), folder.join(name)).unwrap();
    }
    lumen_models::load_tagger("altered", root.path()).unwrap();
    std::fs::write(folder.join("config.json"), "{}").unwrap();
    assert!(refused("altered", root.path()).contains("does not match"));
    std::fs::remove_file(folder.join("SHA256SUMS")).unwrap();
    assert!(refused("altered", root.path()).contains("SHA256SUMS"));
}
