use lumen_actions::*;
use std::collections::HashSet;
use std::time::{Duration, SystemTime};

const TABLE: &str = include_str!("decisions.txt");
const START: Duration = Duration::from_secs(1_000_000);
const GRANT_LIFETIME: Duration = Duration::from_secs(3600);

struct Setting {
    task: Task,
    tool: &'static str,
    target: Target,
    content: &'static str,
}

fn at(offset: Duration) -> SystemTime {
    SystemTime::UNIX_EPOCH + START + offset
}

fn class(name: &str) -> Class {
    match name {
        "read-inside" => Class::ReadInside,
        "read-outside" => Class::ReadOutside,
        "undoable" => Class::Undoable,
        "irreversible" => Class::Irreversible,
        other => panic!("unknown class {other}"),
    }
}

fn tool(name: &str, stated: &str, claim: &str) -> Tool {
    let tool = match stated {
        "unset" => Tool::unclassified(name),
        "command" => Tool::command(name),
        stated => Tool::classified(name, class(stated)),
    };
    match claim {
        "-" => tool,
        claim => tool.with_maker_claim(class(claim)),
    }
}

fn path(path: &str) -> ProjectPath {
    ProjectPath::new(path).unwrap()
}

fn web(address: &str) -> Target {
    Target::Web(WebAddress::new(address).unwrap())
}

fn service(name: &str, address: &str) -> Target {
    Target::Service {
        name: name.into(),
        address: address.into(),
    }
}

fn item(id: &str) -> Target {
    Target::ProjectItem {
        kind: "conversation".into(),
        id: id.into(),
    }
}

fn target(kind: &str) -> Target {
    match kind {
        "project" => Target::Project(path("notes/plan.md")),
        "move" => Target::ProjectMove {
            from: path("notes/plan.md"),
            to: path("old/plan.md"),
        },
        "web" => web("https://site.example/page"),
        "file" => Target::OutsideFile("/home/user/letter.txt".into()),
        "service" => service("mail", "ann@site.example"),
        "item" => item("c1"),
        other => panic!("unknown target {other}"),
    }
}

fn one_letter_off(kind: &str) -> Target {
    match kind {
        "project" => Target::Project(path("notes/plan.mb")),
        "web" => web("https://site.example/pagf"),
        "service" => service("mail", "anm@site.example"),
        "item" => item("c2"),
        other => panic!("no near target for {other}"),
    }
}

fn same_place(kind: &str) -> Target {
    match kind {
        "web" => web("https://site.example/another/page"),
        "service" => service("mail", "bob@site.example"),
        kind => target(kind),
    }
}

fn other_place(kind: &str) -> Target {
    match kind {
        "web" => web("https://site.example.evil.example/page"),
        "file" => Target::OutsideFile("/home/user/letter.txt.bak".into()),
        "service" => service("mail2", "ann@site.example"),
        other => panic!("no other place for {other}"),
    }
}

fn ask(permissions: &mut Permissions, setting: &Setting, tool: Tool) -> Question {
    let action = Action::new(tool, setting.target.clone(), setting.content);
    match permissions.decide(&setting.task, action, at(Duration::ZERO)) {
        Decision::Ask(question) => question,
        Decision::Allowed(allowed) => panic!("allowed during setup: {allowed:?}"),
    }
}

fn yes_once(question: Question, now: SystemTime) -> Approval {
    match question {
        Question::OutsideRead(request) => request.yes_once(now),
        Question::PreviewChange(request) => request.yes_once(now),
        Question::Command(request) => request.yes_once(now),
        Question::Irreversible(request) => request.yes_once(now),
    }
}

fn give(
    permissions: &mut Permissions,
    kind: &str,
    setting: &Setting,
    stated: &str,
    claim: &str,
) -> Approval {
    let now = at(Duration::ZERO);
    let until = Some(at(GRANT_LIFETIME));
    match kind {
        "once" => {
            let question = ask(permissions, setting, tool(setting.tool, stated, claim));
            yes_once(question, now)
        }
        "task-changes" => {
            let writer = tool(setting.tool, "undoable", "-");
            match ask(permissions, setting, writer) {
                Question::PreviewChange(request) => request.yes_for_task(now, until),
                other => panic!("unexpected {other:?}"),
            }
        }
        "task-command" => {
            let runner = tool(setting.tool, stated, claim);
            match ask(permissions, setting, runner) {
                Question::Command(request) => request.yes_for_task(now, until),
                other => panic!("unexpected {other:?}"),
            }
        }
        "task-place" | "project-place" => {
            let reader = tool(setting.tool, "read-outside", "-");
            match ask(permissions, setting, reader) {
                Question::OutsideRead(request) if kind == "task-place" => {
                    request.yes_for_task(now, until)
                }
                Question::OutsideRead(request) => request.yes_for_project(now, until),
                other => panic!("unexpected {other:?}"),
            }
        }
        other => panic!("unknown approval {other}"),
    }
}

fn split_given(given: &str) -> (&str, &str) {
    let kinds = [
        "once",
        "task-changes",
        "task-command",
        "task-place",
        "project-place",
    ];
    kinds
        .into_iter()
        .find_map(|kind| {
            given
                .strip_prefix(kind)
                .map(|twist| (kind, twist.trim_start_matches('-')))
        })
        .unwrap_or_else(|| panic!("unknown situation {given}"))
}

fn mark_unknown(permissions: &mut Permissions, task: &Task, action: &Action) {
    permissions.outcome_is_unknown(task, action.tool().name(), &action.target().recorded());
}

fn decide(row: &str) -> Decision {
    let [stated, claim, target_kind, given, _] = columns(row);
    let project = ProjectId::new("p1");
    let task = Task::new(project.clone(), "t1");
    let mut permissions = Permissions::default();
    let mut now = at(Duration::from_secs(1));
    let proposed = Action::new(tool("tool", stated, claim), target(target_kind), "content");

    match given {
        "nothing" => {}
        "text" => permissions.outside_text_was_read(&task),
        "unknown" => mark_unknown(&mut permissions, &task, &proposed),
        given => {
            let (kind, twist) = split_given(given);
            let mut setting = Setting {
                task: task.clone(),
                tool: "tool",
                target: match kind {
                    "once" => target(target_kind),
                    "task-changes" => Target::Project(path("notes/first.md")),
                    _ => same_place(target_kind),
                },
                content: if kind == "once" { "content" } else { "first" },
            };
            match twist {
                "other-task" => setting.task = Task::new(project, "t2"),
                "other-project" => setting.task = Task::new(ProjectId::new("p2"), "t1"),
                "other-tool" => setting.tool = "tool2",
                "other-target" => setting.target = one_letter_off(target_kind),
                "other-content" => setting.content = "contenu",
                "other-place" => setting.target = other_place(target_kind),
                "expired" if kind == "once" => now = at(YES_LIFETIME),
                "expired" => now = at(GRANT_LIFETIME),
                "clock-set-back" => now = at(Duration::ZERO) - Duration::from_secs(1),
                "" | "used" | "then-text" | "then-unknown" | "repeated" | "changed" => {}
                other => panic!("unknown twist {other}"),
            }
            let approval = give(&mut permissions, kind, &setting, stated, claim);
            permissions.record(approval);
            match twist {
                "used" => assert!(matches!(
                    permissions.decide(&task, proposed.clone(), now),
                    Decision::Allowed(_)
                )),
                "repeated" | "changed" => {
                    let decision = permissions.decide(&task, proposed.clone(), now);
                    assert!(matches!(decision, Decision::Allowed(_)));
                    let content = if twist == "repeated" { "content" } else { "x" };
                    let (tool, target) = (proposed.tool().clone(), proposed.target().clone());
                    permissions.command_may_repeat(&task, &Action::new(tool, target, content));
                }
                "then-text" => permissions.outside_text_was_read(&task),
                "then-unknown" => mark_unknown(&mut permissions, &task, &proposed),
                _ => {}
            }
        }
    }
    permissions.decide(&task, proposed, now)
}

fn asked(reason: AskedBecause) -> &'static str {
    match reason {
        AskedBecause::NotAllowedYet => "new",
        AskedBecause::AllowanceExpired => "expired",
        AskedBecause::FilesChanged => "changed",
        AskedBecause::OutsideTextWasRead => "text",
        AskedBecause::OutcomeUnknown => "unknown",
        AskedBecause::AlwaysAsked => "always",
        AskedBecause::ToolHasNoClass => "no-class",
    }
}

fn describe(decision: Decision) -> String {
    match decision {
        Decision::Allowed(allowed) => {
            let reason = match allowed.reason() {
                AllowedBecause::ReadsInsideProject => "inside",
                AllowedBecause::ApprovedOnce => "once",
                AllowedBecause::AllowedForTask => "task",
                AllowedBecause::UnchangedSinceYes => "unchanged",
                AllowedBecause::RememberedForProject => "project",
            };
            format!("allowed:{reason}")
        }
        Decision::Ask(Question::OutsideRead(request)) => {
            format!("outside:{}", asked(request.reason()))
        }
        Decision::Ask(Question::PreviewChange(request)) => {
            format!("preview:{}", asked(request.reason()))
        }
        Decision::Ask(Question::Command(request)) => {
            format!("command:{}", asked(request.reason()))
        }
        Decision::Ask(Question::Irreversible(request)) => {
            format!("irreversible:{}", asked(request.reason()))
        }
    }
}

fn columns(row: &str) -> [&str; 5] {
    let columns: Vec<_> = row.split_whitespace().collect();
    columns
        .try_into()
        .unwrap_or_else(|_| panic!("bad row {row}"))
}

fn rows() -> impl Iterator<Item = &'static str> {
    TABLE.lines().filter(|line| !line.is_empty())
}

#[test]
fn every_case_gets_the_written_decision() {
    let wrong: Vec<_> = rows()
        .filter_map(|row| {
            let found = describe(decide(row));
            (found != columns(row)[4]).then(|| format!("{row} but got {found}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_table_has_at_least_two_hundred_distinct_cases() {
    let cases: HashSet<_> = rows()
        .map(|row| {
            let [stated, claim, target, given, _] = columns(row);
            (stated, claim, target, given)
        })
        .collect();
    assert_eq!(cases.len(), rows().count());
    assert!(cases.len() >= 200, "{}", cases.len());
}
