use std::path::{Path, PathBuf};

use lumen_core::{Error, Result};

use crate::backend::{BackendRecord, RECORD, verify_weights};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub name: String,
    pub dir: PathBuf,
    pub sha256: String,
    pub bytes: u64,
    pub replaced: bool,
}

fn fail(why: String) -> Error {
    Error::Model(why)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with(['.', '-'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

pub fn install_backend(src: &Path, name: Option<&str>, root: &Path) -> Result<Installed> {
    install_with(src, name, root, &probe)
}

#[cfg(feature = "onnx")]
fn probe(staging: &Path) -> Result<()> {
    crate::onnx::OnnxNli::from_record(staging)
        .map(|_| ())
        .map_err(|e| {
            fail(format!(
                "the checkpoint copies but does not load or score a probe pair ({e}); nothing was installed"
            ))
        })
}

#[cfg(not(feature = "onnx"))]
fn probe(_: &Path) -> Result<()> {
    Ok(())
}

fn install_with(
    src: &Path,
    name: Option<&str>,
    root: &Path,
    probe: &dyn Fn(&Path) -> Result<()>,
) -> Result<Installed> {
    if !src.is_dir() {
        return Err(fail(format!(
            "{} is not a directory; give the folder that holds {RECORD}, model.onnx and tokenizer.json",
            src.display()
        )));
    }
    let record = BackendRecord::load(src)?;
    let sha256 = verify_weights(src, &record)?;
    for needed in ["tokenizer.json", "config.json"] {
        if !src.join(needed).is_file() {
            return Err(fail(format!(
                "{} has no {needed}; a checkpoint folder needs {RECORD}, model.onnx, tokenizer.json and config.json",
                src.display()
            )));
        }
    }
    let name = name.unwrap_or(&record.name);
    if !valid_name(name) {
        return Err(fail(format!(
            "'{name}' is not a usable model name: use letters, digits, '-', '_' and '.', at most 64, not starting with '.' or '-'"
        )));
    }
    if crate::registry::spec(name).is_some() || name == "lexical" {
        return Err(fail(format!(
            "'{name}' is a built-in model id and cannot be replaced; pick another name with --as"
        )));
    }
    let backends = root.join("backends");
    std::fs::create_dir_all(&backends)?;
    let target = backends.join(name);
    let staging = backends.join(format!(".{name}.installing"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging)?;
    }
    let outcome = stage(src, &staging, name, &sha256)
        .and_then(|bytes| probe(&staging).map(|()| bytes))
        .and_then(|bytes| {
            let replaced = target.exists();
            if replaced {
                std::fs::remove_dir_all(&target)?;
            }
            std::fs::rename(&staging, &target)?;
            Ok(Installed {
                name: name.to_string(),
                dir: target.clone(),
                sha256: sha256.clone(),
                bytes,
                replaced,
            })
        });
    if outcome.is_err() && staging.exists() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    outcome
}

fn stage(src: &Path, staging: &Path, name: &str, sha256: &str) -> Result<u64> {
    std::fs::create_dir_all(staging)?;
    let mut bytes = 0;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() || entry.file_name() == RECORD {
            continue;
        }
        bytes += std::fs::copy(entry.path(), staging.join(entry.file_name()))?;
    }
    let text = std::fs::read_to_string(src.join(RECORD))?;
    let mut json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| fail(format!("{RECORD}: {e}")))?;
    json["name"] = serde_json::Value::String(name.to_string());
    let rewritten = serde_json::to_string_pretty(&json).map_err(|e| fail(e.to_string()))? + "\n";
    std::fs::write(staging.join(RECORD), rewritten)?;
    let copied = BackendRecord::load(staging)?;
    let again = verify_weights(staging, &copied)?;
    if again != sha256 {
        return Err(fail(format!(
            "model.onnx changed while it was copied (sha256 {again}, expected {sha256}); is the disk full or failing?"
        )));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lumen-install-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn checkpoint(dir: &Path, weights: &[u8], pinned: Option<&str>) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("model.onnx"), weights).unwrap();
        std::fs::write(dir.join("tokenizer.json"), "{}").unwrap();
        std::fs::write(dir.join("config.json"), "{}").unwrap();
        let sha = pinned
            .map(String::from)
            .unwrap_or_else(|| crate::registry::sha256_file(&dir.join("model.onnx")).unwrap());
        let record = serde_json::json!({
            "name": "student", "input": "pair", "output": "sequence", "supported_index": 1,
            "max_tokens": 64, "thresholds": {"supported": 0.5, "partial": 0.2}, "margin": 0.45,
            "licence": "MIT", "source": "https://example.test/m", "revision": "0", "onnx_sha256": sha
        });
        std::fs::write(dir.join(RECORD), record.to_string()).unwrap();
    }

    #[test]
    fn a_tampered_model_is_refused_with_both_hashes() {
        let root = temp("tamper");
        let src = root.join("src");
        checkpoint(&src, b"weights", Some(&"ab".repeat(32)));
        let e = verify_weights(&src, &BackendRecord::load(&src).unwrap()).unwrap_err();
        let text = e.to_string();
        assert!(text.contains("corrupt or was changed"), "{text}");
        assert!(text.contains(&"ab".repeat(32)), "{text}");
        let e = install_with(&src, None, &root.join("models"), &|_| Ok(())).unwrap_err();
        assert!(e.to_string().contains("corrupt"), "{e}");
        assert!(
            !root
                .join("models")
                .join("backends")
                .join("student")
                .exists()
        );
    }

    #[test]
    fn a_missing_model_file_is_named() {
        let root = temp("missing");
        let src = root.join("src");
        checkpoint(&src, b"weights", None);
        std::fs::remove_file(src.join("model.onnx")).unwrap();
        let e = install_with(&src, None, &root.join("models"), &|_| Ok(())).unwrap_err();
        assert!(e.to_string().contains("model.onnx"), "{e}");
    }

    #[test]
    fn builtin_and_unsafe_names_are_refused() {
        let root = temp("names");
        let src = root.join("src");
        checkpoint(&src, b"weights", None);
        for bad in [
            "nli-deberta-v3-xsmall",
            "lexical",
            "../escape",
            "a/b",
            ".hidden",
            "",
        ] {
            let e = install_with(&src, Some(bad), &root.join("models"), &|_| Ok(())).unwrap_err();
            assert!(!e.to_string().is_empty(), "{bad}");
        }
        assert!(!root.join("models").join("escape").exists());
    }

    #[test]
    fn a_probe_failure_installs_nothing_and_keeps_the_old_copy() {
        let root = temp("probe");
        let src = root.join("src");
        let models = root.join("models");
        checkpoint(&src, b"weights", None);
        install_with(&src, Some("keep"), &models, &|_| Ok(())).unwrap();
        checkpoint(&src, b"other weights", None);
        let e = install_with(&src, Some("keep"), &models, &|_| {
            Err(fail("does not load".into()))
        })
        .unwrap_err();
        assert!(e.to_string().contains("does not load"), "{e}");
        let kept = BackendRecord::load(&models.join("backends").join("keep")).unwrap();
        assert!(verify_weights(&models.join("backends").join("keep"), &kept).is_ok());
        assert_eq!(
            std::fs::read(models.join("backends").join("keep").join("model.onnx")).unwrap(),
            b"weights"
        );
        assert!(!models.join("backends").join(".keep.installing").exists());
    }

    #[test]
    fn an_install_copies_renames_and_replaces() {
        let root = temp("copy");
        let src = root.join("src");
        let models = root.join("models");
        checkpoint(&src, b"weights", None);
        let first = install_with(&src, Some("fast-new"), &models, &|_| Ok(())).unwrap();
        assert!(!first.replaced);
        assert_eq!(first.dir, models.join("backends").join("fast-new"));
        let record = BackendRecord::load(&first.dir).unwrap();
        assert_eq!(record.name, "fast-new");
        assert_eq!(verify_weights(&first.dir, &record).unwrap(), first.sha256);
        checkpoint(&src, b"weights v2", None);
        let second = install_with(&src, Some("fast-new"), &models, &|_| Ok(())).unwrap();
        assert!(second.replaced);
        assert_ne!(first.sha256, second.sha256);
        assert!(
            !models
                .join("backends")
                .join(".fast-new.installing")
                .exists()
        );
    }
}
