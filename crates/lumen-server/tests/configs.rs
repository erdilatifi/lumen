use std::path::PathBuf;

use lumen_server::ServerConfig;
use lumen_server::config::configs_dir_from;

fn configs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs")
}

#[test]
fn every_shipped_pipeline_parses_and_validates() {
    let dir = configs_dir().join("pipelines");
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let pipeline = ServerConfig::pipeline_named(&configs_dir(), &name).unwrap();
        pipeline.validate().unwrap();
        assert_eq!(
            pipeline.name, name,
            "pipeline name must match its file name"
        );
        names.push(name);
    }
    assert!(names.len() >= 5);
}

#[test]
fn configs_are_found_above_the_working_dir_then_beside_the_binary() {
    let root = tempfile::tempdir().unwrap();
    let release = root.path().join("lumen-release");
    let elsewhere = root.path().join("notes").join("deep");
    std::fs::create_dir_all(release.join("configs").join("pipelines")).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    assert_eq!(
        configs_dir_from(&elsewhere, Some(&release)),
        release.join("configs")
    );
    assert_eq!(
        configs_dir_from(&release.join("configs"), None),
        release.join("configs")
    );
    assert_eq!(configs_dir_from(&elsewhere, None), PathBuf::from("configs"));
}

#[test]
fn providers_file_lists_a_local_mock() {
    let text = std::fs::read_to_string(configs_dir().join("providers.yaml")).unwrap();
    let value: serde_yaml_ng::Value = serde_yaml_ng::from_str(&text).unwrap();
    let providers = value["providers"].as_sequence().unwrap();
    assert!(providers.iter().any(|p| p["name"].as_str() == Some("mock")
        && p["local"].as_bool() == Some(true)
        && p["named_only"].as_bool() == Some(true)));
    assert!(
        providers.iter().all(|p| p.get("api_key").is_none()),
        "keys belong in .env, never in configs"
    );
}
