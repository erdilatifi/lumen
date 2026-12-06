use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn markdown(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.ends_with("specs") {
            continue;
        }
        if path.is_dir() {
            markdown(&path, found);
        } else if path.extension().is_some_and(|e| e == "md") {
            found.push(path);
        }
    }
}

fn published(line: &str) -> Vec<&str> {
    line.split_whitespace()
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|w| w[0] == "-p" || w[0] == "--publish")
        .map(|w| w[1].trim_matches(|c| c == '"' || c == '\'' || c == '`'))
        .filter(|p| p.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .collect()
}

#[test]
fn compose_publishes_loopback_only() {
    let root = root();
    let compose = fs::read_to_string(root.join("deploy/docker-compose.yml")).unwrap();
    let mut lines = compose.lines().peekable();
    let mut ports = 0;
    while let Some(line) = lines.next() {
        if line.trim() != "ports:" {
            continue;
        }
        while let Some(entry) = lines.next_if(|l| l.trim_start().starts_with("- ")) {
            let value = entry.trim_start()[2..].trim().trim_matches('"');
            assert!(value.starts_with("127.0.0.1:"), "compose publishes {value}");
            ports += 1;
        }
    }
    assert!(ports > 0, "no ports found in the compose file");

    let dockerfile = fs::read_to_string(root.join("deploy/Dockerfile")).unwrap();
    let cmd = dockerfile.lines().find(|l| l.starts_with("CMD")).unwrap();
    assert!(!cmd.contains("--host"), "Dockerfile CMD hard-codes {cmd}");
    assert!(dockerfile.contains("LUMEN_HOST=0.0.0.0"));

    let mut docs = vec![root.join("README.md")];
    markdown(&root.join("docs"), &mut docs);
    for doc in docs {
        let text = fs::read_to_string(&doc).unwrap();
        for line in text.lines().filter(|l| l.contains("docker")) {
            for port in published(line) {
                assert!(
                    port.starts_with("127.0.0.1:"),
                    "{} publishes {port}",
                    doc.display()
                );
            }
        }
    }
}
