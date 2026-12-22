use std::fs;
use std::path::Path;

fn sources(dir: &Path, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(fs::read_to_string(&path).unwrap());
        }
    }
}

#[test]
fn the_server_and_the_cli_never_name_the_horizon_monitor() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for krate in ["lumen-server", "lumen-cli"] {
        let mut files = Vec::new();
        sources(&root.join(krate), &mut files);
        assert!(!files.is_empty(), "{krate} has no sources");
        for text in files {
            for name in ["HorizonMonitor", "HorizonDesign", "lumen_stats::horizon"] {
                assert!(!text.contains(name), "{krate} names {name}");
            }
        }
    }
}
