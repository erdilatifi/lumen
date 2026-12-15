use std::path::Path;

const STAND_IN: &str = "nli-deberta-v3-xsmall";

fn standin_checkpoint(root: &Path, into: &Path) {
    let source = root.join(STAND_IN);
    std::fs::create_dir_all(into).unwrap();
    for file in ["model.onnx", "tokenizer.json", "config.json"] {
        std::fs::copy(source.join(file), into.join(file)).unwrap();
    }
    let config = std::fs::read_to_string(into.join("config.json")).unwrap();
    let config: serde_json::Value = serde_json::from_str(&config).unwrap();
    let entailment: usize = config["id2label"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, v)| v.as_str().unwrap().eq_ignore_ascii_case("entailment"))
        .map(|(k, _)| k.parse().unwrap())
        .unwrap();
    let sha = lumen_models::sha256_file(&into.join("model.onnx")).unwrap();
    let record = serde_json::json!({
        "name": "trained-student", "input": "pair", "output": "sequence",
        "supported_index": entailment, "max_tokens": 512,
        "thresholds": {"supported": 0.5, "partial": 0.2}, "margin": 0.45,
        "licence": "MIT", "source": "https://huggingface.co/Xenova/nli-deberta-v3-xsmall",
        "revision": "2a4f614a701367a02d51389039afc998faeda637", "onnx_sha256": sha
    });
    std::fs::write(into.join("backend.json"), record.to_string()).unwrap();
}

#[tokio::test]
#[ignore = "needs the nli-deberta-v3-xsmall weights"]
async fn a_checkpoint_installs_loads_and_scores_like_the_model_it_copies() {
    let registry = lumen_models::models_dir();
    let work = std::env::temp_dir().join(format!("lumen-dropin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let checkpoint = work.join("checkpoint");
    standin_checkpoint(&registry, &checkpoint);
    let models = work.join("models");

    let installed = lumen_models::install_backend(&checkpoint, Some("rehearsal"), &models).unwrap();
    assert_eq!(installed.name, "rehearsal");
    assert_eq!(
        installed.sha256,
        lumen_models::sha256_file(&registry.join(STAND_IN).join("model.onnx")).unwrap()
    );

    let (installed_model, installed_sha) = lumen_models::open_verifier("rehearsal", &models)
        .await
        .unwrap();
    let (registry_model, registry_sha) = lumen_models::open_verifier(STAND_IN, &registry)
        .await
        .unwrap();
    assert_eq!(installed_sha, registry_sha);
    assert_eq!(installed_model.id(), "rehearsal");

    let premises = vec![
        "The Eiffel Tower is in Paris and was finished in 1889.".to_string(),
        "Bananas are rich in potassium.".to_string(),
    ];
    for claim in [
        "The Eiffel Tower is in Paris.",
        "The Eiffel Tower is in Berlin.",
        "Bananas contain potassium.",
    ] {
        let a = installed_model.entailment(claim, &premises).unwrap();
        let b = registry_model.entailment(claim, &premises).unwrap();
        for (x, y) in a.iter().zip(&b) {
            assert!((x - y).abs() < 1e-4, "{claim}: installed {x} registry {y}");
        }
    }

    let weights = models.join("backends").join("rehearsal").join("model.onnx");
    let mut bytes = std::fs::read(&weights).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    std::fs::write(&weights, bytes).unwrap();
    for opened in [
        lumen_models::open_verifier("rehearsal", &models)
            .await
            .map(|_| ()),
        lumen_models::load_verifier("rehearsal", &models)
            .await
            .map(|_| ()),
    ] {
        let message = opened.unwrap_err().to_string();
        assert!(message.contains("corrupt or was changed"), "{message}");
    }

    std::fs::remove_dir_all(models.join("backends").join("rehearsal")).unwrap();
    let message = lumen_models::open_verifier("rehearsal", &models)
        .await
        .map(|_| ())
        .unwrap_err()
        .to_string();
    assert!(message.contains("rehearsal"), "{message}");
    let _ = std::fs::remove_dir_all(&work);
}
