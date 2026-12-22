use lumen_core::Result;
use rusqlite::params;
use serde_json::json;

use super::*;
use crate::artefacts::LearnSettings;
use crate::artefacts::tests::{NOW, claim, store};

const SCOPE: &str = "collection:c";
const OLD: &str = "embedder:e;verifier:fast@sha256:aa";
const NEW: &str = "embedder:e;verifier:fast@sha256:bb";

fn score(n: usize) -> f64 {
    0.05 + 0.9 * (n * 37 % 100) as f64 / 100.0
}

fn verdict(score: f64) -> &'static str {
    if score >= 0.5 {
        "supported"
    } else {
        "unsupported"
    }
}

fn labelled(s: &Store, n: usize, label: bool) -> ClaimRecord {
    made_by(s, n, label, "fast", OLD)
}

fn made_by(s: &Store, n: usize, label: bool, backend: &str, model: &str) -> ClaimRecord {
    let score = score(n);
    let c = claim(s, n, score, verdict(score), Some(label));
    s.write()
        .execute(
            "UPDATE claims SET backend = ?2, model_id = ?3 WHERE id = ?1",
            params![c.id, backend, model],
        )
        .unwrap();
    s.claim(&c.id).unwrap().unwrap()
}

fn underrated(s: &Store, range: std::ops::RangeInclusive<usize>) {
    for n in range {
        labelled(s, n, score(n) > 0.15);
    }
}

fn fit(s: &Store, now: i64) -> Option<DisplayFit> {
    s.refresh_display(SCOPE, now).unwrap();
    s.display_fit("c").unwrap()
}

fn current(fit: Option<&DisplayFit>, claim: &ClaimRecord) -> Displayed {
    let newest = DisplayChecker::new(&claim.backend, &claim.model_id);
    displayed(fit, Some(&newest), claim)
}

fn seen(s: &Store, trace: &str) -> Displayed {
    let fit = s.display_fit("c").unwrap();
    let newest = s.newest_checker("c").unwrap();
    let claim = s.claims_for_trace(trace).unwrap().remove(0);
    displayed(fit.as_ref(), newest.as_ref(), &claim)
}

fn withdrawn(s: &Store) -> usize {
    s.learn_events(Some(SCOPE), 100)
        .unwrap()
        .iter()
        .filter(|e| e.kind == "display_withdrawn")
        .count()
}

#[test]
fn the_number_appears_at_fifty_labels_and_is_refitted_only_at_the_next_look() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=49);
    s.learn(&LearnSettings::default(), NOW)?;
    let asked = s.claims_for_trace("trace-10")?.remove(0);
    assert_eq!(s.display_fit("c")?, None);
    assert_eq!(current(None, &asked), Displayed::NotEnoughLabels);

    underrated(&s, 50..=50);
    s.learn(&LearnSettings::default(), NOW + 1)?;
    let first = s.display_fit("c")?.unwrap();
    assert!(first.shown(), "{first:?}");
    assert_eq!((first.look, first.labels, first.answers), (50, 50, 50));
    assert_eq!(first.fitted_at, NOW + 1);
    assert!(first.gain_lower.unwrap() > 0.0);
    let table = &first.reliability;
    assert_eq!(table.iter().map(|b| b.labels).sum::<usize>(), 50);
    assert_eq!(
        table.iter().map(|b| b.supported).sum::<usize>(),
        (1..=50).filter(|&n| score(n) > 0.15).count()
    );
    assert!(table.windows(2).all(|b| b[0].to <= b[1].from));
    for b in table {
        assert!(b.from <= b.mean_probability && b.mean_probability <= b.to);
    }
    let Displayed::Probability(p) = current(Some(&first), &asked) else {
        panic!("{asked:?}")
    };
    assert!(p > asked.score + 0.1 && p < 1.0, "{p}");

    underrated(&s, 51..=99);
    assert_eq!(fit(&s, NOW + 2), Some(first));
    underrated(&s, 100..=100);
    let second = fit(&s, NOW + 3).unwrap();
    assert_eq!((second.look, second.labels), (100, 100));
    assert_eq!(second.fitted_at, NOW + 3);
    assert_eq!(withdrawn(&s), 0);
    Ok(())
}

#[test]
fn looks_count_every_label_while_the_fit_keeps_the_newest_thousand() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=800);
    assert_eq!(fit(&s, NOW).unwrap().look, 800);
    underrated(&s, 801..=1599);
    assert_eq!(fit(&s, NOW + 1).unwrap().look, 800);
    underrated(&s, 1600..=1600);
    let found = fit(&s, NOW + 2).unwrap();
    assert_eq!((found.look, found.labels), (1600, DISPLAY_LABELS));
    let mut newest = Vec::new();
    for n in 601..=1600 {
        newest.push(s.claims_for_trace(&format!("trace-{n}"))?.remove(0).id);
    }
    newest.sort_unstable();
    let stored = s.champion_artefact(SCOPE, DISPLAY)?.unwrap();
    assert_eq!(stored.train_labels_hash, hash(newest.join("\0").as_bytes()));
    assert_eq!(fit(&s, NOW + 3).unwrap().fitted_at, NOW + 2);
    Ok(())
}

#[test]
fn a_later_look_that_fails_hides_the_number_and_waits_for_the_next_look() {
    let (_dir, s) = store();
    underrated(&s, 1..=50);
    assert!(fit(&s, NOW).unwrap().shown());
    for n in 51..=100 {
        labelled(&s, n, score(n) < 0.5);
    }
    let failed = fit(&s, NOW + 1).unwrap();
    assert_eq!(failed.look, 100);
    assert!(!failed.shown(), "{failed:?}");
    let asked = s.claims_for_trace("trace-10").unwrap().remove(0);
    assert_eq!(current(Some(&failed), &asked), Displayed::Hidden);
    underrated(&s, 101..=199);
    assert_eq!(fit(&s, NOW + 2), Some(failed));
}

#[test]
fn a_score_that_is_already_right_shows_nothing() {
    let (_dir, s) = store();
    for n in 1..=50 {
        labelled(&s, n, (n * 61 % 100) as f64 / 100.0 < score(n));
    }
    let found = fit(&s, NOW).unwrap();
    assert_eq!(found.decision, "no_proven_gain");
    let asked = s.claims_for_trace("trace-10").unwrap().remove(0);
    assert_eq!(current(Some(&found), &asked), Displayed::Hidden);
}

#[test]
fn only_trusted_audit_labels_of_this_collection_that_follow_the_score_count() -> Result<()> {
    let changes = [
        "UPDATE claims SET verdict = CASE verdict WHEN 'supported' THEN 'contradicted' ELSE 'supported' END WHERE id = ?1",
        "UPDATE claims SET artefacts = '{\"memory\":{\"applied\":true,\"audit_p\":1.0}}' WHERE id = ?1",
        "UPDATE claims SET audit_p = 0.0 WHERE id = ?1",
        "UPDATE claims SET score = 1.5, verdict = 'supported' WHERE id = ?1",
        "UPDATE claims SET collection_id = 'other' WHERE id = ?1",
        "UPDATE claims SET collection_id = NULL WHERE id = ?1",
        "UPDATE claims SET backend = 'lexical' WHERE id = ?1",
        "UPDATE claim_labels SET status = 'waiting' WHERE claim_id = ?1",
    ];
    for change in changes {
        let (_dir, s) = store();
        underrated(&s, 1..=50);
        let odd = s.claims_for_trace("trace-10")?.remove(0);
        s.write().execute(change, [&odd.id]).unwrap();
        assert_eq!(fit(&s, NOW), None, "{change}");
        underrated(&s, 51..=51);
        assert!(fit(&s, NOW + 1).unwrap().shown(), "{change}");
    }
    Ok(())
}

#[test]
fn a_claim_whose_verdict_was_overruled_gets_no_number() {
    let (_dir, s) = store();
    underrated(&s, 1..=50);
    let found = fit(&s, NOW);
    let asked = s.claims_for_trace("trace-10").unwrap().remove(0);
    assert!(matches!(
        current(found.as_ref(), &asked),
        Displayed::Probability(_)
    ));
    let mut overruled = asked.clone();
    overruled.verdict = "contradicted".into();
    let mut remembered = asked.clone();
    remembered.artefacts = json!({ "memory": { "applied": true } });
    let mut broken = asked.clone();
    broken.score = f64::NAN;
    let mut loose = asked.clone();
    loose.collection_id = None;
    for c in [overruled, remembered, broken, loose] {
        assert_eq!(current(found.as_ref(), &c), Displayed::Hidden, "{c:?}");
        assert_eq!(current(None, &c), Displayed::Hidden);
    }
    let mut noted = asked;
    noted.artefacts = json!({ "memory": { "applied": false } });
    assert!(matches!(
        current(found.as_ref(), &noted),
        Displayed::Probability(_)
    ));
}

#[test]
fn another_checker_or_checker_version_hides_the_number_and_starts_again() {
    for (backend, model) in [("fast", NEW), ("tuned", OLD)] {
        let (_dir, s) = store();
        underrated(&s, 1..=120);
        let old = fit(&s, NOW).unwrap();
        assert_eq!(old.look, 100);
        let next = made_by(&s, 201, score(201) > 0.15, backend, model);
        assert_eq!(current(Some(&old), &next), Displayed::NotEnoughLabels);
        assert_eq!(seen(&s, "trace-201"), Displayed::NotEnoughLabels);
        assert_eq!(fit(&s, NOW + 1), None);
        assert_eq!(seen(&s, "trace-201"), Displayed::NotEnoughLabels);
        assert_eq!(seen(&s, "trace-10"), Displayed::Hidden);
        assert_eq!(withdrawn(&s), 1);
        for n in 202..=249 {
            made_by(&s, n, score(n) > 0.15, backend, model);
        }
        assert_eq!(fit(&s, NOW + 2), None);
        made_by(&s, 250, score(250) > 0.15, backend, model);
        let new = fit(&s, NOW + 3).unwrap();
        assert_eq!((new.look, new.labels), (50, 50));
        assert!(matches!(
            current(Some(&new), &next),
            Displayed::Probability(_)
        ));
        assert_eq!(seen(&s, "trace-10"), Displayed::Hidden);
        assert_eq!(withdrawn(&s), 1);
    }
}

#[test]
fn a_checker_that_returns_gets_its_fit_back_without_another_look() {
    let (_dir, s) = store();
    underrated(&s, 1..=120);
    let first = fit(&s, NOW).unwrap();
    for (round, n) in [(1, 201), (2, 203)] {
        made_by(&s, n, true, "lexical", "embedder:e;verifier:lexical");
        assert_eq!(fit(&s, NOW + 10 * round), None);
        labelled(&s, n + 1, score(n + 1) > 0.15);
        assert_eq!(fit(&s, NOW + 10 * round + 1), Some(first.clone()));
        assert_eq!(withdrawn(&s), round as usize);
    }
    let made = s.stored_artefacts().unwrap();
    assert_eq!(made.iter().filter(|a| a.kind == DISPLAY).count(), 1);
    underrated(&s, 303..=380);
    assert_eq!(fit(&s, NOW + 40).unwrap().look, 200);
}

#[test]
fn a_withdrawn_fit_made_with_a_deleted_label_does_not_return() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=60);
    let first = fit(&s, NOW).unwrap();
    assert_eq!(first.labels, 60);
    made_by(&s, 201, true, "lexical", "embedder:e;verifier:lexical");
    assert_eq!(fit(&s, NOW + 1), None);
    let gone = s.claims_for_trace("trace-10")?.remove(0);
    s.write()
        .execute(
            "INSERT INTO labellers (id, principal, created_at) VALUES ('r', 'r', 1)",
            [],
        )
        .unwrap();
    s.write()
        .execute(
            "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
             VALUES ('j', ?1, 'r', 'supported', 'human', 'blind', 'audit', '{}', 5)",
            [&gone.id],
        )
        .unwrap();
    let done = s.forget_trace("trace-10", NOW + 2)?.unwrap();
    assert_eq!((done.flagged.len(), done.revoked.len()), (1, 0));
    labelled(&s, 202, score(202) > 0.15);
    let again = fit(&s, NOW + 3).unwrap();
    assert_eq!((again.labels, again.fitted_at), (60, NOW + 3));
    Ok(())
}

#[test]
fn a_label_deleted_while_a_refresh_runs_leaves_no_fit_behind() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=60);
    let made = fit(&s, NOW).unwrap();
    let id = s.champion_artefact(SCOPE, DISPLAY)?.unwrap().id;
    s.write()
        .execute(
            "INSERT INTO labellers (id, principal, created_at) VALUES ('r', 'r', 1)",
            [],
        )
        .unwrap();
    let gone = s.claims_for_trace("trace-10")?.remove(0).id;
    let kept = s.claims_for_trace("trace-11")?.remove(0).id;
    s.write()
        .execute(
            "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
             VALUES ('j', ?1, 'r', 'supported', 'human', 'blind', 'audit', '{}', 5)",
            [&gone],
        )
        .unwrap();
    assert_eq!(
        s.forget_trace("trace-10", NOW + 1)?.unwrap().revoked,
        std::slice::from_ref(&id)
    );

    s.withdraw_display(SCOPE, &id, NOW + 2)?;
    let stored = s.stored_artefacts()?;
    assert_eq!(
        stored.iter().find(|a| a.id == id).unwrap().status,
        "revoked"
    );
    assert_eq!(withdrawn(&s), 0);
    let checker = DisplayChecker::new("fast", OLD);
    assert_eq!(s.restore_display(SCOPE, &checker, None, NOW + 2)?, None);

    s.store_display(SCOPE, &made, &[&gone, &kept], NOW + 3)?;
    assert_eq!(s.display_fit("c")?, None);
    s.store_display(SCOPE, &made, &[&kept], NOW + 3)?;
    assert_eq!(s.display_fit("c")?, Some(made));
    Ok(())
}

#[test]
fn a_label_given_after_the_refresh_began_waits_for_the_next_one() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=60);
    let late = s.claims_for_trace("trace-10")?.remove(0).id;
    s.write()
        .execute(
            "INSERT INTO labellers (id, principal, created_at) VALUES ('r', 'r', 1)",
            [],
        )
        .unwrap();
    s.write()
        .execute(
            "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
             VALUES ('j', ?1, 'r', 'supported', 'human', 'blind', 'audit', '{}', ?2)",
            params![late, NOW + 1],
        )
        .unwrap();
    let first = fit(&s, NOW).unwrap();
    assert_eq!(first.labels, 59);
    s.forget_trace("trace-10", NOW + 2)?.unwrap();
    assert_eq!(s.display_fit("c")?, Some(first));
    Ok(())
}

#[test]
fn a_fit_withdrawn_before_an_alarm_does_not_return_after_it() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=60);
    assert!(fit(&s, NOW).unwrap().shown());
    made_by(&s, 201, true, "lexical", "embedder:e;verifier:lexical");
    assert_eq!(fit(&s, NOW + 1), None);
    s.record_event(SCOPE, "alarm", &json!({}), NOW + 2)?;
    labelled(&s, 202, score(202) > 0.15);
    assert_eq!(fit(&s, NOW + 3), None);
    Ok(())
}

#[test]
fn a_change_of_another_model_keeps_the_number() {
    let (_dir, s) = store();
    underrated(&s, 1..=50);
    let first = fit(&s, NOW);
    let next = made_by(&s, 51, true, "fast", "embedder:f;verifier:fast@sha256:aa");
    assert_eq!(fit(&s, NOW + 1), first);
    assert!(matches!(
        current(first.as_ref(), &next),
        Displayed::Probability(_)
    ));
}

#[test]
fn an_alarm_withdraws_the_number_and_only_later_labels_count() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=100);
    s.learn(&LearnSettings::default(), NOW)?;
    assert_eq!(s.display_fit("c")?.unwrap().look, 100);
    for n in 101..=300 {
        let c = claim(&s, n, 0.99, "supported", Some(false));
        s.write()
            .execute(
                "UPDATE claims SET model_id = ?2 WHERE id = ?1",
                params![c.id, OLD],
            )
            .unwrap();
    }
    assert!(s.learn(&LearnSettings::default(), NOW + 1)?[0].rolled_back);
    assert_eq!(s.display_fit("c")?, None);
    assert_eq!(withdrawn(&s), 1);
    assert!(s.champion_artefact(SCOPE, DISPLAY)?.is_none());

    let start = NOW as usize + 1;
    underrated(&s, start + 1..=start + 49);
    assert_eq!(fit(&s, NOW + 100), None);
    underrated(&s, start + 50..=start + 50);
    let again = fit(&s, NOW + 101).unwrap();
    assert_eq!((again.look, again.labels), (50, 50));
    assert_eq!(again.since, Some(NOW + 1));
    Ok(())
}

#[test]
fn an_alarm_hides_the_number_before_the_next_pass() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=50);
    assert!(fit(&s, NOW).is_some());
    s.record_event(SCOPE, "alarm", &json!({}), NOW + 1)?;
    assert_eq!(s.display_fit("c")?, None);
    Ok(())
}

#[test]
fn deleting_a_threshold_after_an_alarm_does_not_bring_old_labels_back() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=100);
    s.record_event(SCOPE, "alarm", &json!({}), NOW)?;
    s.write().execute("DELETE FROM champions", []).unwrap();
    assert_eq!(fit(&s, NOW + 1), None);
    Ok(())
}

#[test]
fn a_look_changes_no_claim_and_no_other_learner() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=100);
    let claims = s.claims_for_collection("c", 200)?;
    let others = |s: &Store| -> Result<_> {
        let mut status = s.learn_status(NOW)?;
        status.scopes.iter_mut().for_each(|x| x.display = None);
        Ok(status)
    };
    let before = others(&s)?;
    assert!(fit(&s, NOW).unwrap().shown());
    assert_eq!(s.claims_for_collection("c", 200)?, claims);
    assert_eq!(others(&s)?, before);
    Ok(())
}

fn status(s: &Store) -> DisplayStatus {
    s.learn_status(NOW)
        .unwrap()
        .scopes
        .remove(0)
        .display
        .unwrap()
}

#[test]
fn the_learning_state_counts_labels_and_says_why_no_number_is_shown() {
    let (_dir, s) = store();
    underrated(&s, 1..=49);
    let waiting = status(&s);
    assert_eq!((waiting.labels, waiting.shown), (49, false));
    assert_eq!(waiting.reason.as_deref(), Some("too_few_labels"));
    assert_eq!((waiting.fitted_at, waiting.reliability.len()), (None, 0));

    underrated(&s, 50..=50);
    let ready = status(&s);
    assert_eq!((ready.labels, ready.shown), (50, false));
    assert_eq!(ready.reason.as_deref(), Some("waiting_for_fit"));
    assert_eq!((ready.fitted_at, ready.reliability.len()), (None, 0));

    let first = fit(&s, NOW).unwrap();
    underrated(&s, 51..=60);
    let shown = status(&s);
    assert_eq!((shown.labels, shown.shown), (60, true));
    assert_eq!((shown.reason, shown.fitted_at), (None, Some(NOW)));
    assert_eq!(shown.reliability, first.reliability);

    for n in 61..=100 {
        labelled(&s, n, score(n) < 0.5);
    }
    assert!(!fit(&s, NOW + 1).unwrap().shown());
    let failed = status(&s);
    assert_eq!((failed.labels, failed.shown), (100, false));
    assert_eq!(
        failed.reason,
        s.display_fit("c").unwrap().map(|f| f.decision)
    );

    made_by(&s, 101, true, "fast", NEW);
    let changed = status(&s);
    assert_eq!((changed.labels, changed.shown), (1, false));
    assert_eq!(changed.reason.as_deref(), Some("too_few_labels"));
}

#[test]
fn audited_claims_without_a_final_label_are_counted_as_waiting() -> Result<()> {
    let (_dir, s) = store();
    underrated(&s, 1..=54);
    let states = [
        "status = 'needs_second_label', supported = NULL",
        "status = 'adjudicate', supported = 1",
        "status = 'pending'",
    ];
    for (n, state) in (50..).zip(states) {
        let id = s.claims_for_trace(&format!("trace-{n}"))?.remove(0).id;
        s.write()
            .execute(
                &format!("UPDATE claim_labels SET {state} WHERE claim_id = ?1"),
                [&id],
            )
            .unwrap();
    }
    let now = status(&s);
    assert_eq!((now.labels, now.waiting), (51, 2));
    assert_eq!(fit(&s, NOW).unwrap().labels, 51);

    let skipped = s.claims_for_trace("trace-51")?.remove(0).id;
    s.write()
        .execute("UPDATE claims SET audit_p = 0.0 WHERE id = ?1", [&skipped])
        .unwrap();
    assert_eq!(status(&s).waiting, 1);
    Ok(())
}

#[test]
fn the_shown_percentage_is_whole_and_never_certain() {
    for (p, percent) in [
        (0.0, 1),
        (0.004, 1),
        (0.126, 13),
        (0.5, 50),
        (0.999, 99),
        (1.0, 99),
    ] {
        assert_eq!(Displayed::Probability(p).percent(), Some(percent), "{p}");
    }
    assert_eq!(Displayed::NotEnoughLabels.percent(), None);
    assert_eq!(Displayed::Hidden.percent(), None);
}
