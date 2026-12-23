use std::io::ErrorKind;
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::process::{Command, Output};

const BUILT_WITH_KEY: bool =
    matches!(option_env!("LUMEN_UPDATE_KEY"), Some(key) if !key.is_empty());

fn update(root: &Path, server: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lumen"))
        .args(["update", "--json"])
        .args(args)
        .current_dir(root)
        .env("LUMEN_DATA_DIR", root.join("data"))
        .env("LUMEN_UPDATE_KEY", "11".repeat(32))
        .env("LUMEN_UPDATE_URL", server)
        .output()
        .unwrap()
}

#[test]
fn a_build_without_a_key_never_updates() {
    if BUILT_WITH_KEY {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = format!("http://{}/latest.json", listener.local_addr().unwrap());
    for args in [
        &[][..],
        &["--check"],
        &["--download"],
        &["--apply"],
        &["--apply", "--file", "latest.json"],
    ] {
        let output = update(root.path(), &server, args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            r#"{"state":"off"}"#,
            "{args:?}"
        );
    }
    assert!(!root.path().join("data/updates").exists());
    assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
}

#[test]
fn a_skipped_version_is_remembered() {
    let root = tempfile::tempdir().unwrap();
    let output = update(root.path(), "", &["--skip", "9.0.0"]);
    assert!(output.status.success(), "{output:?}");
    let saved = std::fs::read(root.path().join("data/update.json")).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["skipped"], "9.0.0");
}
