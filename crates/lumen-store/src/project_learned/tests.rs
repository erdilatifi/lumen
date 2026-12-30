use super::*;
use crate::{
    FactKind, FactOrigin, LOCAL_WORKSPACE, NewArtefact, NewFact, NewProject, NewPromotion,
    PROJECT_SIGNAL_LIMIT, RERANKER,
};

const HERE: &str = LOCAL_WORKSPACE;

struct Desk {
    _dir: tempfile::TempDir,
    store: Store,
    project: String,
}

fn desk() -> Desk {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("lumen.db")).unwrap();
    let new = NewProject {
        name: "tea".into(),
        ..Default::default()
    };
    let project = store.create_project(HERE, &new, "erin").unwrap().id;
    Desk {
        _dir: dir,
        store,
        project,
    }
}

impl Desk {
    fn promoted(&self) -> String {
        let scope = project_scope(&self.project);
        let mut weights = [0.0; FEATURES.len()];
        weights[2] = -1.5;
        self.store
            .promote_artefact(
                &NewArtefact {
                    kind: RERANKER,
                    scope: &scope,
                    base_model: "fused",
                    train_labels_hash: "h",
                    payload: json!({ "features": FEATURES, "weights": weights }),
                    gate_report: Some(json!({ "gates": { "train_pairs": 41 } })),
                },
                5,
            )
            .unwrap();
        let id = self
            .store
            .champion_artefact(&scope, RERANKER)
            .unwrap()
            .unwrap()
            .id;
        let new = NewPromotion {
            artefact_id: id.clone(),
            action: PromotionAction::Promoted,
            score_before: 0.5,
            score_after: 0.7,
        };
        self.store
            .record_promotion(HERE, &self.project, &new, BY_LEARNING)
            .unwrap();
        id
    }

    fn confirm(&self, statement: &str) {
        let new = NewFact {
            project_id: Some(self.project.clone()),
            kind: FactKind::Fact,
            statement: statement.into(),
            origin: FactOrigin::Conversation,
            level: None,
            source: None,
            readable_collections: vec![],
            valid_from: None,
            expires_at: None,
        };
        let id = self.store.remember_fact(HERE, &new, "erin").unwrap().0.id;
        self.store.confirm_fact(HERE, &id, "erin").unwrap();
    }

    fn learned(&self) -> ProjectLearned {
        self.store.project_learned(HERE, &self.project).unwrap()
    }

    fn switch(&self, enabled: bool, now: i64) {
        self.store
            .set_project_learning(HERE, &self.project, enabled, now)
            .unwrap();
    }

    fn periods(&self) -> Vec<IgnoredPeriod> {
        self.store.ignored_periods(&self.project).unwrap()
    }
}

fn period(from: i64, until: Option<i64>) -> IgnoredPeriod {
    IgnoredPeriod { from, until }
}

#[test]
fn a_change_is_told_with_its_scores_its_evidence_and_what_it_weighs() {
    let d = desk();
    let order = d.promoted();
    let learned = d.learned();
    assert!(learned.enabled);
    assert_eq!(learned.trial, None);
    assert_eq!(learned.changes.len(), 1);
    let change = &learned.changes[0];
    assert_eq!(change.order_id, order);
    assert_eq!((change.score_before, change.score_after), (0.5, 0.7));
    assert_eq!(change.comparisons, Some(41));
    assert_eq!(change.weights[FEATURES[2]], -1.5);
    assert!(change.by_lumen && change.can_undo);
}

#[test]
fn an_undone_change_stays_in_the_list_and_cannot_be_undone_again() {
    let d = desk();
    let order = d.promoted();
    d.store
        .undo_project_ranking(HERE, &d.project, &order, "erin", lumen_core::now_ms())
        .unwrap();
    let changes = d.learned().changes;
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].action, PromotionAction::Undone);
    assert!(!changes[0].by_lumen);
    assert!(changes.iter().all(|c| !c.can_undo));
}

#[test]
fn a_switched_off_project_uses_no_order_of_its_own_and_gets_it_back() {
    let d = desk();
    d.promoted();
    assert!(d.store.project_weights(&d.project).unwrap().is_some());
    d.switch(false, 10);
    d.switch(false, 20);
    assert_eq!(d.periods(), [period(10, None)]);
    assert!(!d.learned().enabled);
    assert_eq!(d.learned().changes.len(), 1);
    assert_eq!(d.store.project_weights(&d.project).unwrap(), None);
    d.switch(true, 30);
    d.switch(true, 40);
    assert_eq!(d.periods(), [period(10, Some(30))]);
    assert!(d.store.project_weights(&d.project).unwrap().is_some());
}

#[test]
fn what_happens_while_learning_is_off_is_never_counted() {
    let d = desk();
    d.switch(false, 10);
    d.confirm("Tea at four.");
    assert_eq!(d.learned().signals.signals, 0);
    d.switch(true, lumen_core::now_ms());
    assert_eq!(d.learned().signals.signals, 0);
    std::thread::sleep(std::time::Duration::from_millis(5));
    d.confirm("Coffee at nine.");
    assert_eq!(d.learned().signals.signals, 1);
}

#[test]
fn a_reset_forgets_what_was_learned_and_keeps_what_the_user_said() {
    let d = desk();
    d.promoted();
    d.confirm("Tea at four.");
    let found = d.store.read_project_signals(HERE, &d.project).unwrap();
    d.store
        .keep_project_signals(HERE, &d.project, &found, 1)
        .unwrap();
    let now = lumen_core::now_ms();
    d.store
        .reset_project_learning(HERE, &d.project, now)
        .unwrap();
    let learned = d.learned();
    assert!(learned.enabled && learned.changes.is_empty());
    assert_eq!(learned.signals.signals, 0);
    assert_eq!(d.store.project_weights(&d.project).unwrap(), None);
    assert!(d.store.stored_artefacts().unwrap().is_empty());
    assert_eq!(d.periods(), [period(0, Some(now))]);
    let scope = project_scope(&d.project);
    let left = d
        .store
        .learn_events(Some(&scope), PROJECT_SIGNAL_LIMIT)
        .unwrap();
    assert_eq!(left.len(), 1);
    let said = d.store.learning_signals(HERE, &d.project).unwrap();
    assert_eq!(said.len(), 1);
}

#[test]
fn a_reset_leaves_a_switched_off_project_off() {
    let d = desk();
    d.switch(false, 10);
    d.store
        .reset_project_learning(HERE, &d.project, 50)
        .unwrap();
    assert!(!d.learned().enabled);
    assert_eq!(d.periods(), [period(0, Some(50)), period(50, None)]);
}

#[test]
fn another_workspace_can_neither_read_nor_switch_nor_reset() {
    let d = desk();
    d.promoted();
    let away = "elsewhere";
    assert!(d.store.project_learned(away, &d.project).is_err());
    assert!(
        d.store
            .set_project_learning(away, &d.project, false, 1)
            .is_err()
    );
    assert!(d.store.reset_project_learning(away, &d.project, 1).is_err());
    assert!(d.learned().enabled);
    assert_eq!(d.learned().changes.len(), 1);
}

#[test]
fn a_deleted_project_keeps_no_ignored_period() {
    let d = desk();
    d.switch(false, 10);
    d.store.delete_project(HERE, &d.project).unwrap();
    assert!(d.periods().is_empty());
}

#[test]
fn a_count_read_before_a_switch_or_a_reset_is_never_written() {
    let switched_off: fn(&Desk) = |d| d.switch(false, 10);
    let off_and_on: fn(&Desk) = |d| {
        d.switch(false, 10);
        d.switch(true, 20);
    };
    let reset: fn(&Desk) = |d| {
        d.store
            .reset_project_learning(HERE, &d.project, 10)
            .unwrap();
    };
    for (name, change) in [
        ("off", switched_off),
        ("off and on", off_and_on),
        ("reset", reset),
    ] {
        let d = desk();
        d.confirm("Tea at four.");
        let read = d.store.read_project_signals(HERE, &d.project).unwrap();
        change(&d);
        assert!(
            !d.store
                .keep_project_signals(HERE, &d.project, &read, 30)
                .unwrap(),
            "{name}"
        );
        let scope = project_scope(&d.project);
        let events = d.store.learn_events(Some(&scope), 10).unwrap();
        assert!(events.iter().all(|e| e.kind != SIGNALS_EVENT), "{name}");
    }
}

#[test]
fn a_switched_off_project_is_not_looked_at_until_it_is_on_again() {
    let d = desk();
    let due = |d: &Desk| {
        let projects = d.store.projects_to_look_at(10).unwrap();
        projects.iter().any(|(_, project)| *project == d.project)
    };
    assert!(due(&d));
    d.switch(false, 10);
    assert!(!due(&d));
    d.switch(true, 20);
    assert!(due(&d));
}
