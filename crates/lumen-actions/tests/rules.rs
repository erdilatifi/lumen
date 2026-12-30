use lumen_actions::*;
use std::time::{Duration, SystemTime};

const NOW: SystemTime = SystemTime::UNIX_EPOCH;

fn task() -> Task {
    Task::new(ProjectId::new("p"), "t")
}

fn web(address: &str) -> Target {
    Target::Web(WebAddress::new(address).unwrap())
}

fn mail(content: &str) -> Action {
    Action::new(
        Tool::classified("send_mail", Class::Irreversible),
        Target::Service {
            name: "mail".into(),
            address: "ann@site.example".into(),
        },
        content,
    )
}

fn open(address: &str) -> Action {
    Action::new(
        Tool::classified("open_page", Class::ReadOutside),
        web(address),
        "",
    )
}

fn write(target: Target) -> Action {
    Action::new(Tool::classified("write_file", Class::Undoable), target, "x")
}

fn note() -> Target {
    Target::Project(ProjectPath::new("note.md").unwrap())
}

fn approve_mail(permissions: &mut Permissions, content: &str) {
    match permissions.decide(&task(), mail(content), NOW) {
        Decision::Ask(Question::Irreversible(request)) => permissions.record(request.yes_once(NOW)),
        other => panic!("{other:?}"),
    }
}

fn approve_page_for_task(permissions: &mut Permissions, address: &str) {
    match permissions.decide(&task(), open(address), NOW) {
        Decision::Ask(Question::OutsideRead(request)) => {
            permissions.record(request.yes_for_task(NOW, None));
        }
        other => panic!("{other:?}"),
    }
}

fn is_allowed(decision: Decision) -> bool {
    matches!(decision, Decision::Allowed(_))
}

#[test]
fn a_question_and_a_permit_carry_the_exact_action() {
    let mut permissions = Permissions::default();
    match permissions.decide(&task(), mail("hello"), NOW) {
        Decision::Ask(Question::Irreversible(request)) => {
            assert_eq!(request.action(), &mail("hello"));
            permissions.record(request.yes_once(NOW));
        }
        other => panic!("{other:?}"),
    }
    match permissions.decide(&task(), mail("hello"), NOW) {
        Decision::Allowed(allowed) => assert_eq!(allowed.into_action(), mail("hello")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_yes_allows_one_run() {
    let mut permissions = Permissions::default();
    approve_mail(&mut permissions, "hello");
    assert!(is_allowed(permissions.decide(&task(), mail("hello"), NOW)));
    assert!(!is_allowed(permissions.decide(&task(), mail("hello"), NOW)));
}

#[test]
fn asking_about_another_action_does_not_use_up_a_yes() {
    let mut permissions = Permissions::default();
    approve_mail(&mut permissions, "hello");
    assert!(!is_allowed(permissions.decide(&task(), mail("hellp"), NOW)));
    assert!(is_allowed(permissions.decide(&task(), mail("hello"), NOW)));
}

#[test]
fn a_yes_lasts_until_just_before_its_lifetime_ends() {
    let end = NOW + YES_LIFETIME;
    for (now, expected) in [(end - Duration::from_millis(1), true), (end, false)] {
        let mut permissions = Permissions::default();
        approve_mail(&mut permissions, "hello");
        assert_eq!(
            is_allowed(permissions.decide(&task(), mail("hello"), now)),
            expected
        );
    }
}

#[test]
fn a_yes_does_not_survive_a_stricter_class_for_the_same_tool() {
    let mut permissions = Permissions::default();
    let page = "https://site.example/";
    match permissions.decide(&task(), open(page), NOW) {
        Decision::Ask(Question::OutsideRead(request)) => permissions.record(request.yes_once(NOW)),
        other => panic!("{other:?}"),
    }
    let stricter = Action::new(
        Tool::classified("open_page", Class::ReadOutside).with_maker_claim(Class::Irreversible),
        web(page),
        "",
    );
    assert!(!is_allowed(permissions.decide(&task(), stricter, NOW)));
    assert!(is_allowed(permissions.decide(&task(), open(page), NOW)));
}

#[test]
fn a_later_claim_cannot_take_back_a_stricter_one() {
    let tool = Tool::classified("t", Class::ReadInside)
        .with_maker_claim(Class::Irreversible)
        .with_maker_claim(Class::ReadInside);
    assert_eq!(Action::new(tool, note(), "").class(), Class::Irreversible);
}

#[test]
fn outside_text_ends_task_permission_for_outside_places_but_not_for_project_files() {
    let mut permissions = Permissions::default();
    let page = "https://site.example/1";
    approve_page_for_task(&mut permissions, page);
    match permissions.decide(&task(), write(note()), NOW) {
        Decision::Ask(Question::PreviewChange(request)) => {
            permissions.record(request.yes_for_task(NOW, None));
        }
        other => panic!("{other:?}"),
    }
    assert!(is_allowed(permissions.decide(&task(), open(page), NOW)));

    permissions.outside_text_was_read(&task());

    assert!(!is_allowed(permissions.decide(&task(), open(page), NOW)));
    assert!(is_allowed(permissions.decide(&task(), write(note()), NOW)));
    assert!(!is_allowed(permissions.decide(
        &task(),
        write(web(page)),
        NOW
    )));
    assert!(!is_allowed(permissions.decide(&task(), mail("x"), NOW)));
}

#[test]
fn a_task_permission_given_after_outside_text_does_not_reach_outside() {
    let mut permissions = Permissions::default();
    let page = "https://site.example/1";
    permissions.outside_text_was_read(&task());
    approve_page_for_task(&mut permissions, page);
    assert!(!is_allowed(permissions.decide(&task(), open(page), NOW)));
}

#[test]
fn outside_text_in_one_task_leaves_another_task_alone() {
    let mut permissions = Permissions::default();
    let page = "https://site.example/1";
    approve_page_for_task(&mut permissions, page);
    permissions.outside_text_was_read(&Task::new(ProjectId::new("p"), "other"));
    assert!(is_allowed(permissions.decide(&task(), open(page), NOW)));
}

#[test]
fn an_unknown_outcome_asks_again_for_that_tool_and_target_only() {
    let mut permissions = Permissions::default();
    match permissions.decide(&task(), write(note()), NOW) {
        Decision::Ask(Question::PreviewChange(request)) => {
            permissions.record(request.yes_for_task(NOW, None));
        }
        other => panic!("{other:?}"),
    }
    permissions.outcome_is_unknown(&task(), "write_file", &note().recorded());
    let request = match permissions.decide(&task(), write(note()), NOW) {
        Decision::Ask(Question::PreviewChange(request)) => request,
        other => panic!("{other:?}"),
    };
    assert_eq!(request.reason(), AskedBecause::OutcomeUnknown);
    let changed = Action::new(write(note()).tool().clone(), note(), "x ");
    match permissions.decide(&task(), changed, NOW) {
        Decision::Ask(Question::PreviewChange(request)) => {
            assert_eq!(request.reason(), AskedBecause::OutcomeUnknown);
        }
        other => panic!("a changed text ran without a question: {other:?}"),
    }
    let other = Target::Project(ProjectPath::new("other.md").unwrap());
    assert!(is_allowed(permissions.decide(&task(), write(other), NOW)));
    let another_task = Task::new(ProjectId::new("p"), "other");
    match permissions.decide(&another_task, write(note()), NOW) {
        Decision::Ask(Question::PreviewChange(request)) => {
            assert_eq!(request.reason(), AskedBecause::NotAllowedYet);
        }
        other => panic!("{other:?}"),
    }
    permissions.record(request.yes_once(NOW));
    assert!(is_allowed(permissions.decide(&task(), write(note()), NOW)));
}

fn run(command: &str, files: &str) -> Action {
    let target = Target::ProjectItem {
        kind: "command".into(),
        id: command.into(),
    };
    Action::new(Tool::command("run_command"), target, files)
}

fn run_once(permissions: &mut Permissions, action: Action, reason: AskedBecause) {
    match permissions.decide(&task(), action.clone(), NOW) {
        Decision::Ask(Question::Command(request)) => {
            assert_eq!(request.reason(), reason);
            permissions.record(request.yes_once(NOW));
        }
        other => panic!("{other:?}"),
    }
    assert!(is_allowed(permissions.decide(&task(), action, NOW)));
}

#[test]
fn a_command_repeats_only_on_the_files_its_approved_run_left() {
    let mut permissions = Permissions::default();
    permissions.command_may_repeat(&task(), &run("tests", "a"));
    run_once(
        &mut permissions,
        run("tests", "a"),
        AskedBecause::NotAllowedYet,
    );
    permissions.command_may_repeat(&task(), &run("tests", "b"));
    assert!(is_allowed(permissions.decide(
        &task(),
        run("tests", "b"),
        NOW
    )));
    permissions.command_may_repeat(&task(), &run("tests", "c"));
    assert!(!is_allowed(permissions.decide(
        &task(),
        run("tests", "a"),
        NOW
    )));
    run_once(
        &mut permissions,
        run("tests", "c"),
        AskedBecause::FilesChanged,
    );
    assert!(!is_allowed(permissions.decide(
        &task(),
        run("tests", "b"),
        NOW
    )));
}

#[test]
fn a_command_allowed_for_the_task_lets_no_other_command_run() {
    let mut permissions = Permissions::default();
    match permissions.decide(&task(), run("tests", "a"), NOW) {
        Decision::Ask(Question::Command(request)) => {
            permissions.record(request.yes_for_task(NOW, None));
        }
        other => panic!("{other:?}"),
    }
    assert!(is_allowed(permissions.decide(
        &task(),
        run("tests", "b"),
        NOW
    )));
    assert!(!is_allowed(permissions.decide(
        &task(),
        run("deploy", "a"),
        NOW
    )));
}
