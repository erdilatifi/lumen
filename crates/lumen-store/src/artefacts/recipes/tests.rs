use serde_json::json;

use super::*;
use crate::artefacts::tests::{NOW, claim, store};

fn document(eta: f64, audit_p: f64, h8: &str) -> Value {
    json!({
        "format": RECIPE_FORMAT,
        "generation": 2,
        "knobs": {
            "prior_strength": 20.0, "accept_threshold": 0.96, "rereview": 0.2,
            "eta": eta, "audit_p": audit_p,
        },
        "fixed": fixed_knobs(),
        "domains": { "claim-check": {
            "prior_strength": 10.0, "accept_threshold": 0.95, "rereview": 0.2,
            "eta": 0.005, "audit_p": 0.02,
        } },
        "evidence": { "h8": h8 },
    })
}

fn after_shadow() -> i64 {
    NOW + SHADOW_DAYS * DAY_MS
}

fn verdicts(s: &Store, count: usize) -> Vec<String> {
    (1..=count)
        .flat_map(|n| s.claims_for_trace(&format!("trace-{n}")).unwrap())
        .map(|c| c.verdict)
        .collect()
}

fn status(s: &Store, id: &str) -> String {
    s.recipes()
        .unwrap()
        .into_iter()
        .find(|a| a.id == id)
        .unwrap()
        .status
}

#[test]
fn staging_refuses_what_this_version_cannot_apply() {
    let (_dir, s) = store();
    let mut other = document(0.01, 0.02, "pass");
    other["format"] = json!("lumen-recipe/2");
    assert!(s.stage_recipe(&other, None, NOW).is_err());
    let mut loose = document(0.01, 0.02, "pass");
    loose["knobs"]["accept_threshold"] = json!(0.9);
    assert!(s.stage_recipe(&loose, None, NOW).is_err());
    let mut fixed = document(0.01, 0.02, "pass");
    fixed["fixed"]["l3"]["lora_rank"] = json!(16);
    assert!(s.stage_recipe(&fixed, None, NOW).is_err());
    assert!(
        s.stage_recipe(&document(0.01, 0.01, "pass"), None, NOW)
            .is_err()
    );
    assert!(
        s.stage_recipe(&document(0.01, 0.02, "pass"), Some("missing"), NOW)
            .is_err()
    );
    assert!(s.recipes().unwrap().is_empty());
    let id = s
        .stage_recipe(&document(0.01, 0.02, "pass"), Some("claim-check"), NOW)
        .unwrap();
    assert!(
        s.stage_recipe(&document(0.01, 0.02, "pass"), Some("claim-check"), NOW)
            .is_err()
    );
    assert_eq!(status(&s, &id), "shadow");
    assert_eq!(s.champion_recipe().unwrap(), None);
}

#[test]
fn a_recipe_ships_only_after_shadow_and_every_gate_and_moves_no_verdict() {
    let (_dir, s) = store();
    for n in 1..=40 {
        claim(&s, n, 0.9, "supported", Some(true));
    }
    let before = verdicts(&s, 40);
    let id = s
        .stage_recipe(&document(0.02, 0.05, "pass"), None, NOW)
        .unwrap();
    s.learn(&LearnSettings::default(), NOW + DAY_MS).unwrap();
    assert_eq!(status(&s, &id), "shadow");
    assert_eq!(s.champion_recipe().unwrap(), None);
    s.learn(&LearnSettings::default(), after_shadow()).unwrap();
    assert_eq!(status(&s, &id), "champion");
    assert_eq!(s.champion_recipe().unwrap().unwrap().eta, 0.02);
    assert_eq!(verdicts(&s, 40), before);
    let report = s.recipes().unwrap().remove(0).gate_report.unwrap();
    for name in ["G1_floors", "G4_labels_to_target", "G5_shadow"] {
        assert!(
            report["gates"]
                .as_array()
                .unwrap()
                .iter()
                .any(|g| g["name"] == name && g["passed"] == true),
            "{name} {report}"
        );
    }
    let raised = claim(&s, 41, 0.9, "supported", None);
    let stored = s.claims_for_trace(&raised.trace_id).unwrap();
    assert!((stored[0].audit_p - 1.0).abs() < 1e-9);
}

#[test]
fn a_champion_recipe_raises_the_audit_rate_of_new_claims_but_never_an_opt_out() {
    let (_dir, s) = store();
    s.stage_recipe(&document(0.005, 0.08, "pass"), None, NOW)
        .unwrap();
    s.learn(&LearnSettings::default(), after_shadow()).unwrap();
    let trace = claim(&s, 1, 0.9, "supported", None).trace_id;
    let mut template = s.claims_for_trace(&trace).unwrap().remove(0);
    for (id, p, want) in [("a", 0.02, 0.08), ("b", 0.0, 0.0), ("c", 0.5, 0.5)] {
        template.id = id.into();
        template.audit_p = p;
        s.insert_claims(std::slice::from_ref(&template)).unwrap();
        let stored = s.claims_for_trace(&trace).unwrap();
        let found = stored.iter().find(|c| c.id == id).unwrap();
        assert!((found.audit_p - want).abs() < 1e-9, "{id}");
    }
}

#[test]
fn evidence_that_h8_failed_refuses_the_recipe() {
    let (_dir, s) = store();
    claim(&s, 1, 0.9, "supported", Some(true));
    let id = s
        .stage_recipe(&document(0.02, 0.05, "fail"), None, NOW)
        .unwrap();
    s.learn(&LearnSettings::default(), after_shadow()).unwrap();
    assert_eq!(status(&s, &id), "rejected");
    assert_eq!(s.champion_recipe().unwrap(), None);
}

#[test]
fn a_recipe_that_moves_a_cut_without_a_holdout_is_refused() {
    let (_dir, s) = store();
    for n in 1..=30 {
        claim(&s, n, 0.9, "supported", Some(n > 2));
    }
    let challenger = LoopRecipe {
        eta: 0.05,
        ..LoopRecipe::default()
    };
    let plans = s
        .plans(&challenger, &LearnSettings::default(), NOW)
        .unwrap();
    assert!(plans[0].challenger_cut > plans[0].champion_cut + EPSILON);
    let id = s
        .stage_recipe(&labelled_as_shipped(0.05, 0.02, "pass"), None, NOW)
        .unwrap();
    s.learn(&LearnSettings::default(), after_shadow()).unwrap();
    assert_eq!(status(&s, &id), "rejected");
    let report = s.recipes().unwrap().remove(0).gate_report.unwrap();
    assert!(report.to_string().contains("holdout_missing"), "{report}");
}

#[test]
fn an_alarm_rolls_the_recipe_back() {
    let (_dir, s) = store();
    let id = s
        .stage_recipe(&document(0.02, 0.05, "pass"), None, NOW)
        .unwrap();
    s.learn(&LearnSettings::default(), after_shadow()).unwrap();
    assert_eq!(status(&s, &id), "champion");
    for n in 1..=80 {
        claim(&s, n, 0.99, "supported", Some(false));
    }
    let reports = s
        .learn(&LearnSettings::default(), after_shadow() + 1)
        .unwrap();
    assert!(reports[0].rolled_back);
    assert_eq!(status(&s, &id), "rolled_back");
    assert_eq!(s.champion_recipe().unwrap(), None);
}

#[test]
fn the_shipped_artefact_is_refused_because_h8_failed() {
    let artefact: Value = serde_json::from_str(include_str!(
        "../../../../../benchmarks/results/recipe/linux-recipe.json"
    ))
    .unwrap();
    assert_eq!(artefact["evidence"]["h8"], "fail");
    let (_dir, s) = store();
    for n in 1..=40 {
        claim(&s, n, 0.9, "supported", Some(true));
    }
    let before = verdicts(&s, 40);
    let id = s.stage_recipe(&artefact, None, NOW).unwrap();
    s.learn(&LearnSettings::default(), after_shadow()).unwrap();
    assert_eq!(status(&s, &id), "rejected");
    assert_eq!(s.champion_recipe().unwrap(), None);
    assert_eq!(verdicts(&s, 40), before);
    let report = s.recipes().unwrap().remove(0).gate_report.unwrap();
    let passed = |name: &str| {
        report["gates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["name"] == name)
            .unwrap()["passed"]
            == true
    };
    assert!(passed("G1_floors") && passed("G5_shadow"));
    assert!(!passed("G4_labels_to_target"));
}

fn shipped_knobs(audit_p: f64, h8: &str) -> Value {
    labelled_as_shipped(0.005, audit_p, h8)
}

fn labelled_as_shipped(eta: f64, audit_p: f64, h8: &str) -> Value {
    let mut doc = document(eta, audit_p, h8);
    doc["knobs"]["prior_strength"] = json!(10.0);
    doc["knobs"]["accept_threshold"] = json!(0.95);
    doc
}

#[test]
fn the_recipe_gates_compare_what_each_recipe_would_propose_not_the_served_cut() {
    let (_dir, s) = store();
    for n in 1..=30 {
        claim(&s, n, 0.9, "supported", Some(true));
    }
    s.promote_artefact(
        &crate::NewArtefact {
            kind: crate::THRESHOLD,
            scope: "collection:c",
            base_model: "lumen-verify",
            train_labels_hash: "t",
            payload: json!({ "cut": 0.8, "certified": 0.5, "global_cut": 0.5 }),
            gate_report: None,
        },
        NOW,
    )
    .unwrap();
    let challenger = LoopRecipe {
        audit_p: 0.05,
        ..LoopRecipe::default()
    };
    let plans = s
        .plans(&challenger, &LearnSettings::default(), NOW)
        .unwrap();
    assert_eq!(plans.len(), 1);
    assert!((plans[0].champion_cut - plans[0].challenger_cut).abs() < EPSILON);
    assert!(plans[0].flips.is_empty());
    let id = s
        .stage_recipe(&shipped_knobs(0.05, "pass"), None, NOW)
        .unwrap();
    s.learn(&LearnSettings::default(), after_shadow()).unwrap();
    assert_eq!(status(&s, &id), "champion");
}

#[test]
fn a_spent_holdout_budget_keeps_the_recipe_waiting_instead_of_rejecting_it() {
    let (_dir, s) = store();
    let id = s
        .stage_recipe(&document(0.05, 0.02, "pass"), None, NOW)
        .unwrap();
    let staged = s.recipes().unwrap().remove(0);
    let example = Example {
        score: 0.9,
        shipped: true,
        label: true,
    };
    let plan = |queries: u32| Plan {
        scope: "collection:c".into(),
        global_cut: 0.5,
        champion_cut: 0.5,
        challenger_cut: 0.6,
        holdout: vec![example; 100],
        train: vec![example; 100],
        holdout_id: None,
        queries,
        flips: Vec::new(),
    };
    let budget = recipe::Settings::new(0.5).query_budget;
    let spent = s
        .recipe_gates(&staged, &[plan(budget)], &LearnSettings::default(), 0)
        .unwrap();
    assert_eq!(spent["waiting"], true);
    let open = s
        .recipe_gates(&staged, &[plan(budget - 1)], &LearnSettings::default(), 0)
        .unwrap();
    assert!(open.get("waiting").is_none());
    assert!(open.to_string().contains("G2"), "{open}");
    assert_eq!(status(&s, &id), "shadow");
}

#[test]
fn a_rollback_restores_the_recipe_that_was_replaced_not_a_stale_parent() {
    let (_dir, s) = store();
    let first = s
        .stage_recipe(&document(0.02, 0.05, "pass"), None, NOW)
        .unwrap();
    s.learn(&LearnSettings::default(), after_shadow()).unwrap();
    assert_eq!(status(&s, &first), "champion");
    let second = s
        .stage_recipe(&shipped_knobs(0.05, "pass"), None, after_shadow() + 1)
        .unwrap();
    let staged = s.recipes().unwrap();
    let parent = |id: &str, all: &[StoredArtefact]| {
        all.iter().find(|a| a.id == id).unwrap().parent_id.clone()
    };
    assert_eq!(parent(&second, &staged), Some(first.clone()));
    for n in 1..=80 {
        claim(&s, n, 0.99, "supported", Some(false));
    }
    let reports = s
        .learn(&LearnSettings::default(), after_shadow() + 2)
        .unwrap();
    assert!(reports[0].rolled_back);
    assert_eq!(status(&s, &first), "rolled_back");
    assert_eq!(s.champion_recipe().unwrap(), None);
    s.learn(&LearnSettings::default(), 3 * after_shadow())
        .unwrap();
    assert_eq!(status(&s, &second), "champion");
    assert_eq!(parent(&second, &s.recipes().unwrap()), None);
}
