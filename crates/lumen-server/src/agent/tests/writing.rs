use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::slice;
use std::sync::OnceLock;

use lumen_store::NewProject;

use super::*;
use crate::agent::tools::Writer;

const OLD: &str = "old\ntext\n";
const NEW: &str = "new\ntext\n";
const CHILD_FOLDER: &str = "LUMEN_CHILD_FOLDER";
const CHILD_STEP: &str = "LUMEN_CHILD_STEP";
const CHILD_CHANGE: &str = "LUMEN_CHILD_CHANGE";
const STEPS: [Step; 5] = [
    Step::SaveCopy,
    Step::WriteNew,
    Step::Replace,
    Step::Put,
    Step::Finish,
];

struct Change {
    path: &'static str,
    tool: &'static str,
    before: Option<&'static str>,
    after: Option<&'static str>,
}

const CHANGES: [Change; 3] = [
    Change {
        path: "notes/plan.md",
        tool: "write_project_file",
        before: Some(OLD),
        after: Some(NEW),
    },
    Change {
        path: "notes/fresh.md",
        tool: "write_project_file",
        before: None,
        after: Some(NEW),
    },
    Change {
        path: "notes/plan.md",
        tool: "delete_project_file",
        before: Some(OLD),
        after: None,
    },
];

impl Change {
    fn call(&self) -> (&str, String) {
        let input = match self.after {
            Some(text) => json!({"path": self.path, "text": text}),
            None => json!({"path": self.path}),
        };
        (self.tool, input.to_string())
    }

    fn steps(&self) -> impl Iterator<Item = Step> {
        let deletes = self.after.is_none();
        STEPS
            .into_iter()
            .filter(move |step| !deletes || *step != Step::WriteNew)
    }
}

fn prepared() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in ["project/notes", "project/other", "project/.git", "outside"] {
        std::fs::create_dir_all(dir.path().join(name)).unwrap();
    }
    for name in [
        "project/notes/plan.md",
        "project/other/plan.md",
        "outside/plan.md",
    ] {
        std::fs::write(dir.path().join(name), OLD).unwrap();
    }
    dir
}

fn desk() -> OpenAgent {
    OpenAgent::in_folder(prepared())
}

fn watched(at: impl Fn(&Path, Step) -> io::Result<()> + Send + Sync + 'static) -> OpenAgent {
    let dir = prepared();
    let root = dir.path().to_owned();
    OpenAgent::with(dir, Secrets::in_memory(), move |step| at(&root, step))
}

impl OpenAgent {
    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().join("project").join(path)
    }

    fn text(&self, path: &str) -> Option<String> {
        text_of(&self.at(path))
    }

    fn copy(&self, id: &str) -> PathBuf {
        let all = self.dir.path().join("changes");
        all.join(LOCAL_WORKSPACE).join(id)
    }

    fn writer(&self) -> Kit {
        let folder = ProjectFolder::open(&self.at(""), &[]).unwrap();
        let changes = Arc::clone(&self.changes);
        Kit::new(Writer { folder, changes }.tools()).unwrap()
    }

    async fn carry_out(
        &self,
        calls_made: &[(&str, &str)],
        mut decide: impl FnMut(&Pending) -> Answer,
    ) -> Report {
        let script = Script::new(vec![calls("", calls_made), says("ok")]);
        let (job, mut events) = job(self.writer());
        let answering = async {
            while let Some(event) = events.recv().await {
                if let Event::Asked(pending) = event {
                    let answer = decide(&pending);
                    self.answer(&pending.record.id, answer, "key:7").unwrap();
                }
            }
        };
        let (report, ()) = tokio::join!(self.run(&script, job), answering);
        report.unwrap()
    }

    async fn change(&self, change: &Change) -> ActionRecord {
        self.change_after(change, || {}).await
    }

    async fn change_after(&self, change: &Change, meanwhile: impl Fn()) -> ActionRecord {
        let (tool, input) = change.call();
        let report = self
            .carry_out(&[(tool, &input)], |_| {
                meanwhile();
                Answer::Once
            })
            .await;
        report.actions[0].clone()
    }

    fn undone(&self, id: &str, seen: Option<&str>) -> ActionRecord {
        match self.undo(id, "key:7", seen).unwrap() {
            Undo::Ended(record) => *record,
            other => panic!("{other:?}"),
        }
    }

    fn shown_undone(&self, of: &ActionRecord) -> Vec<String> {
        let records = self
            .store
            .actions_of_task(LOCAL_WORKSPACE, &of.task)
            .unwrap();
        let mut undone: Vec<_> = self.changes.undone(&records).into_iter().collect();
        undone.sort();
        undone
    }

    fn nothing_is_left_over(&self) {
        let names = std::fs::read_dir(self.at("notes")).unwrap();
        let hidden: Vec<_> = names
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with('.'))
            .collect();
        assert!(hidden.is_empty(), "{hidden:?}");
    }
}

fn text_of(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => panic!("{error}"),
    }
}

fn swap_for_a_link(root: &Path, to: &str) {
    let notes = root.join("project/notes");
    std::fs::rename(&notes, root.join("moved")).unwrap();
    crate::agent::tools::link_folder(&root.join(to), &notes);
}

#[tokio::test]
async fn every_change_is_shown_and_asked_and_written_as_shown() {
    let desk = desk();
    let made: Vec<_> = CHANGES.iter().map(Change::call).collect();
    let made: Vec<_> = made.iter().map(|(tool, i)| (*tool, i.as_str())).collect();
    let mut asked = Vec::new();
    let report = desk
        .carry_out(&made[..2], |pending| {
            assert_eq!(desk.text("notes/fresh.md"), None);
            assert_eq!(pending.answers, [Answer::No, Answer::Once]);
            asked.push(pending.preview.clone().unwrap());
            Answer::Once
        })
        .await;
    assert_eq!(states(&report), [ActionState::Done; 2]);
    assert_eq!(report.read, Vec::<String>::new());
    let shown = |before: Option<&str>, after: Option<&str>| Preview::Change {
        before: before.map(str::to_owned),
        after: after.map(str::to_owned),
    };
    assert_eq!(asked, [shown(Some(OLD), Some(NEW)), shown(None, Some(NEW))]);
    assert_eq!(desk.text("notes/plan.md").as_deref(), Some(NEW));
    assert_eq!(desk.text("notes/fresh.md").as_deref(), Some(NEW));

    let report = desk
        .carry_out(&made[2..], |pending| {
            assert_eq!(pending.preview, Some(shown(Some(NEW), None)));
            Answer::Once
        })
        .await;
    assert_eq!(states(&report), [ActionState::Done]);
    assert_eq!(desk.text("notes/plan.md"), None);
    desk.nothing_is_left_over();
}

#[tokio::test]
async fn a_refused_change_leaves_no_trace_on_the_disk() {
    let desk = desk();
    for change in &CHANGES {
        let (tool, input) = change.call();
        let report = desk.carry_out(&[(tool, &input)], |_| Answer::No).await;
        assert_eq!(states(&report), [ActionState::Refused]);
        assert_eq!(desk.text(change.path).as_deref(), change.before);
        let id = &report.actions[0].id;
        assert!(desk.undo(id, "key:7", None).is_err());
    }
    assert!(!desk.dir.path().join("changes").exists());
}

#[tokio::test]
async fn a_file_changed_after_the_question_is_left_as_the_person_wrote_it() {
    const THEIRS: &str = "written by the person";
    for change in &CHANGES {
        let early = desk();
        let path = early.at(change.path);
        let record = early
            .change_after(change, || std::fs::write(&path, THEIRS).unwrap())
            .await;
        assert!(!early.dir.path().join("changes").exists());
        let place = change.path;
        let late = watched(move |root, step| match step {
            Step::Replace => std::fs::write(root.join("project").join(place), THEIRS),
            _ => Ok(()),
        });
        let late_record = late.change(change).await;
        for (desk, record) in [(early, record), (late, late_record)] {
            assert_eq!(record.state, ActionState::Failed, "{}", record.note);
            assert_eq!(desk.text(change.path).as_deref(), Some(THEIRS));
            desk.nothing_is_left_over();
        }
    }
}

#[tokio::test]
async fn a_file_deleted_after_the_question_does_not_come_back() {
    for change in [&CHANGES[0], &CHANGES[2]] {
        let desk = desk();
        let path = desk.at(change.path);
        let record = desk
            .change_after(change, || std::fs::remove_file(&path).unwrap())
            .await;
        assert_eq!(record.state, ActionState::Failed);
        assert_eq!(desk.text(change.path), None);
        desk.nothing_is_left_over();
    }
}

#[tokio::test]
async fn a_folder_swapped_for_a_link_after_the_yes_is_not_followed() {
    for to in ["outside", "project/other"] {
        for change in &CHANGES {
            let early = desk();
            let root = early.dir.path().to_owned();
            let record = early
                .change_after(change, || swap_for_a_link(&root, to))
                .await;
            let late = watched(move |root, step| {
                if step == Step::Replace {
                    swap_for_a_link(root, to);
                }
                Ok(())
            });
            let late_record = late.change(change).await;
            for (desk, record) in [(early, record), (late, late_record)] {
                assert_eq!(record.state, ActionState::Failed, "{}", record.note);
                let there = desk.dir.path().join(to);
                assert_eq!(text_of(&there.join("plan.md")).as_deref(), Some(OLD));
                assert_eq!(text_of(&there.join("fresh.md")), None);
            }
        }
    }
}

#[tokio::test]
async fn a_full_disk_at_any_step_leaves_the_old_or_the_new_file_whole() {
    for change in &CHANGES {
        for fails_at in change.steps() {
            let desk = watched(move |_, step| match step == fails_at {
                true => Err(ErrorKind::StorageFull.into()),
                false => Ok(()),
            });
            let record = desk.change(change).await;
            let now = desk.text(change.path);
            if fails_at == Step::Finish {
                assert_eq!(record.state, ActionState::Unknown);
                assert_eq!(now.as_deref(), change.after);
                let desk = desk.restarted();
                assert_eq!(desk.undone(&record.id, None).state, ActionState::Done);
                assert_eq!(desk.text(change.path).as_deref(), change.before);
            } else {
                assert_eq!(record.state, ActionState::Failed, "{fails_at:?}");
                assert_eq!(now.as_deref(), change.before);
                assert!(!desk.copy(&record.id).exists());
                desk.nothing_is_left_over();
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_before_the_file_is_replaced_keeps_the_old_file() {
    for change in &CHANGES {
        let stop: Arc<OnceLock<Stop>> = Arc::default();
        let (ended, wait) = std::sync::mpsc::channel::<()>();
        let (left, has_left) = std::sync::mpsc::channel::<()>();
        let (wait, left) = (StdMutex::new(wait), StdMutex::new(Some(left)));
        let pressed = Arc::clone(&stop);
        let desk = watched(move |_, step| {
            if step == Step::Replace {
                let _left = locked(&left).take();
                pressed.get().unwrap().press();
                let _ = locked(&wait).recv();
            }
            Ok(())
        });
        let (tool, input) = change.call();
        let script = Script::new(vec![calls("", &[(tool, &input)])]);
        let (job, mut events) = job(desk.writer());
        stop.set(job.stop.clone()).ok().unwrap();
        let answering = async {
            while let Some(event) = events.recv().await {
                if let Event::Asked(pending) = event {
                    let id = &pending.record.id;
                    desk.answer(id, Answer::Once, "key:7").unwrap();
                }
            }
        };
        let (report, ()) = tokio::join!(desk.run(&script, job), answering);
        assert_eq!(states(&report.unwrap()), [ActionState::Unknown]);
        tokio::time::sleep(Duration::from_millis(50)).await;
        drop(ended);
        assert!(has_left.recv().is_err());
        let settled = locked(&desk.changes.one_at_a_time);
        assert_eq!(desk.text(change.path).as_deref(), change.before);
        desk.nothing_is_left_over();
        drop(settled);
    }
}

#[tokio::test]
async fn a_change_is_undone_after_a_restart_and_the_undo_can_be_undone() {
    for change in &CHANGES {
        let desk = desk();
        let record = desk.change(change).await;
        assert_eq!(record.state, ActionState::Done, "{}", record.note);
        let desk = desk.restarted();
        let undo = desk.undone(&record.id, None);
        assert_eq!(undo.state, ActionState::Done, "{}", undo.note);
        assert_eq!(
            (undo.tool.as_str(), &undo.target),
            ("undo_change", &record.target)
        );
        assert_eq!(undo.decided_by.as_deref(), Some("key:7"));
        assert_eq!(desk.text(change.path).as_deref(), change.before);
        assert!(desk.undo(&record.id, "key:7", None).is_err());

        let desk = desk.restarted();
        assert_eq!(desk.undone(&undo.id, None).state, ActionState::Done);
        assert_eq!(desk.text(change.path).as_deref(), change.after);
        desk.nothing_is_left_over();
    }
}

#[tokio::test]
async fn what_shows_as_undone_follows_every_undo_of_an_undo() {
    let desk = desk();
    let made = desk.change(&CHANGES[0]).await;
    assert!(desk.shown_undone(&made).is_empty());
    let first = desk.undone(&made.id, None);
    assert_eq!(desk.shown_undone(&made), slice::from_ref(&made.id));
    let second = desk.undone(&first.id, None);
    assert_eq!(desk.shown_undone(&made), slice::from_ref(&first.id));
    desk.undone(&second.id, None);
    let mut both = [made.id.clone(), second.id];
    both.sort();
    assert_eq!(desk.shown_undone(&made), both);
}

#[tokio::test]
async fn an_undo_is_settled_when_nothing_more_can_be_noted_beside_the_change() {
    let desk = desk();
    let made = desk.change(&CHANGES[0]).await;
    std::fs::create_dir(desk.copy(&made.id).join("undone")).unwrap();
    assert_eq!(desk.undone(&made.id, None).state, ActionState::Done);
    assert_eq!(desk.shown_undone(&made), slice::from_ref(&made.id));
}

#[tokio::test]
async fn an_undo_shows_what_the_person_changed_since_and_asks() {
    for change in &CHANGES {
        let desk = desk();
        let id = desk.change(change).await.id;
        let mut seen: Option<String> = None;
        for theirs in ["first", "second"] {
            std::fs::write(desk.at(change.path), theirs).unwrap();
            let Undo::ChangedSince { state, now, saved } =
                desk.undo(&id, "key:7", seen.as_deref()).unwrap()
            else {
                panic!("the change of the person was not shown");
            };
            assert_eq!(now.as_deref(), Some(theirs.as_bytes()));
            assert_eq!(saved.as_deref(), change.before.map(str::as_bytes));
            assert_eq!(desk.text(change.path).as_deref(), Some(theirs));
            seen = Some(state);
        }
        let undo = desk.undone(&id, seen.as_deref());
        assert_eq!(undo.state, ActionState::Done);
        assert_eq!(desk.text(change.path).as_deref(), change.before);
        desk.undone(&undo.id, None);
        assert_eq!(desk.text(change.path).as_deref(), Some("second"));
    }
}

#[tokio::test]
async fn a_file_the_person_deleted_since_is_not_brought_back_without_a_question() {
    let desk = desk();
    let id = desk.change(&CHANGES[0]).await.id;
    std::fs::remove_file(desk.at(CHANGES[0].path)).unwrap();
    let shown = desk.undo(&id, "key:7", None).unwrap();
    let Undo::ChangedSince { state, now, .. } = shown else {
        panic!("{shown:?}");
    };
    assert_eq!((now, desk.text(CHANGES[0].path)), (None, None));
    desk.undone(&id, Some(&state));
    assert_eq!(desk.text(CHANGES[0].path).as_deref(), Some(OLD));
}

#[tokio::test]
async fn only_the_person_who_asked_can_undo_and_only_a_change() {
    let desk = desk();
    let id = desk.change(&CHANGES[0]).await.id;
    for (id, by) in [
        (id.as_str(), "key:8"),
        ("../changes", "key:7"),
        ("", "key:7"),
        ("none", "key:7"),
    ] {
        let refused = desk.undo(id, by, None);
        assert!(matches!(refused, Err(Error::NotFound(_))), "{refused:?}");
    }
    assert_eq!(desk.text(CHANGES[0].path).as_deref(), Some(NEW));
}

#[tokio::test]
async fn an_undo_does_not_follow_a_link_or_write_a_damaged_copy() {
    let linked = desk();
    let id = linked.change(&CHANGES[0]).await.id;
    std::fs::write(linked.dir.path().join("outside/plan.md"), NEW).unwrap();
    swap_for_a_link(linked.dir.path(), "outside");
    assert!(linked.undo(&id, "key:7", None).is_err());
    let outside = text_of(&linked.dir.path().join("outside/plan.md"));
    assert_eq!(outside.as_deref(), Some(NEW));

    let moved = desk();
    let id = moved.change(&CHANGES[0]).await.id;
    let (project, elsewhere) = (moved.at(""), moved.dir.path().join("elsewhere"));
    std::fs::rename(&project, &elsewhere).unwrap();
    crate::agent::tools::link_folder(&elsewhere, &moved.dir.path().join("project"));
    assert!(moved.undo(&id, "key:7", None).is_err());
    assert_eq!(moved.text(CHANGES[0].path).as_deref(), Some(NEW));

    let damaged = desk();
    let id = damaged.change(&CHANGES[0]).await.id;
    let copy = damaged.copy(&id).join("before");
    std::fs::write(copy, "something else").unwrap();
    assert!(damaged.undo(&id, "key:7", None).is_err());
    assert_eq!(damaged.text(CHANGES[0].path).as_deref(), Some(NEW));
}

#[tokio::test]
async fn a_path_that_may_not_be_read_may_not_be_written() {
    let desk = desk();
    let root = desk.dir.path();
    crate::agent::tools::link_folder(&root.join("outside"), &desk.at("way-out"));
    crate::agent::tools::link_folder(&desk.at(".git"), &desk.at("git"));
    let locked_file = desk.at("locked.md");
    std::fs::write(&locked_file, OLD).unwrap();
    let mut permissions = std::fs::metadata(&locked_file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&locked_file, permissions).unwrap();
    std::fs::write(desk.at("picture.png"), [0xff, 0xfe, 0x00]).unwrap();
    for path in [
        "../outside/plan.md",
        "../outside/fresh.md",
        "notes/../../outside/fresh.md",
        "..\\outside\\fresh.md",
        "/tmp/fresh.md",
        "C:/fresh.md",
        "C:fresh.md",
        "//localhost/C$/fresh.md",
        "",
        ".env",
        ".git/config",
        "git/config",
        "way-out/plan.md",
        "way-out/fresh.md",
        "missing/fresh.md",
        "notes",
        "notes/plan.md:stream",
        "notes/fresh.md.",
        "notes/fresh.md ",
        "notes/NUL",
        "NOTES~1/fresh.md",
        "locked.md",
        "picture.png",
    ] {
        for change in [&CHANGES[0], &CHANGES[2]] {
            let input = match change.after {
                Some(text) => json!({"path": path, "text": text}),
                None => json!({"path": path}),
            };
            let made = [(change.tool, &*input.to_string())];
            let report = desk.carry_out(&made, |_| panic!("asked for {path}")).await;
            assert!(report.actions.is_empty(), "{path}");
        }
    }
    let same = json!({"path": "notes/plan.md", "text": OLD}).to_string();
    let nothing_new = [("write_project_file", &*same)];
    let report = desk.carry_out(&nothing_new, |_| panic!("asked")).await;
    assert!(report.actions.is_empty());
    assert_eq!(text_of(&root.join("outside/plan.md")).as_deref(), Some(OLD));
    assert_eq!(std::fs::read_dir(root.join("outside")).unwrap().count(), 1);
}

#[cfg(unix)]
#[tokio::test]
async fn a_linked_file_that_leads_outside_is_not_written() {
    let desk = desk();
    let outside = desk.dir.path().join("outside");
    for name in ["plan.md", "fresh.md"] {
        std::os::unix::fs::symlink(outside.join(name), desk.at("notes/link.md")).unwrap();
        let input = json!({"path": "notes/link.md", "text": NEW}).to_string();
        let made = [("write_project_file", &*input)];
        let report = desk.carry_out(&made, |_| panic!("asked for {name}")).await;
        assert!(report.actions.is_empty(), "{name}");
        std::fs::remove_file(desk.at("notes/link.md")).unwrap();
    }
    assert_eq!(text_of(&outside.join("plan.md")).as_deref(), Some(OLD));
    assert_eq!(text_of(&outside.join("fresh.md")), None);
}

#[cfg(unix)]
#[tokio::test]
async fn a_private_file_stays_private_in_the_copy_and_after_the_undo() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    for change in [&CHANGES[0], &CHANGES[2]] {
        let desk = desk();
        let path = desk.at(change.path);
        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o600)).unwrap();
        let id = desk.change(change).await.id;
        let copy = desk.copy(&id);
        assert_eq!(mode(&copy.join("before")), 0o600);
        assert_eq!(mode(copy.parent().unwrap()), 0o700);
        assert_eq!(mode(&desk.dir.path().join("changes")), 0o700);
        if change.after.is_some() {
            assert_eq!(mode(&path), 0o600);
        }
        desk.undone(&id, None);
        assert_eq!(mode(&path), 0o600);
    }
}

#[cfg(windows)]
fn icacls(path: &Path, arguments: &[&str]) {
    let done = Command::new("icacls").arg(path).args(arguments).output();
    let done = done.unwrap();
    assert!(done.status.success(), "{done:?}");
}

#[cfg(windows)]
#[tokio::test]
async fn a_private_file_keeps_its_access_list_and_its_copy_is_private() {
    use crate::agent::access::Access;
    const EVERYONE: &str = "*S-1-1-0:(OI)(CI)R";
    const ONLY_THE_OWNER: [&str; 3] = ["/inheritance:r", "/grant:r", "*S-1-3-4:F"];
    let lets_everyone_in = |path: &Path| {
        let access = serde_json::to_string(&Access::of(path).unwrap()).unwrap();
        access.contains(";WD)")
    };
    for change in [&CHANGES[0], &CHANGES[2]] {
        let desk = desk();
        icacls(desk.dir.path(), &["/grant", EVERYONE]);
        let path = desk.at(change.path);
        std::fs::write(desk.at("notes/open.md"), OLD).unwrap();
        assert!(lets_everyone_in(&desk.at("notes/open.md")));
        icacls(&path, &ONLY_THE_OWNER);
        let private = Access::of(&path).unwrap();
        let record = desk.change(change).await;
        assert_eq!(record.state, ActionState::Done, "{}", record.note);
        assert!(!lets_everyone_in(&desk.copy(&record.id).join("before")));
        if change.after.is_some() {
            assert_eq!(Access::of(&path).unwrap(), private);
        }
        let undo = desk.undone(&record.id, None);
        assert_eq!(undo.state, ActionState::Done, "{}", undo.note);
        assert_eq!(Access::of(&path).unwrap(), private);
    }
}

#[cfg(windows)]
#[tokio::test]
async fn a_file_whose_access_list_forbids_writing_is_not_replaced() {
    let desk = desk();
    icacls(&desk.at(CHANGES[0].path), &["/deny", "*S-1-1-0:(WD)"]);
    for change in [&CHANGES[0], &CHANGES[2]] {
        let (tool, input) = change.call();
        let report = desk.carry_out(&[(tool, &input)], |_| panic!("asked")).await;
        assert!(report.actions.is_empty());
    }
    assert_eq!(desk.text(CHANGES[0].path).as_deref(), Some(OLD));
}

#[tokio::test]
async fn a_file_that_appears_in_the_last_moment_is_not_replaced() {
    const THEIRS: &str = "written by the person";
    let desk = watched(|root, step| match step {
        Step::Put => std::fs::write(root.join("project/notes/fresh.md"), THEIRS),
        _ => Ok(()),
    });
    let record = desk.change(&CHANGES[1]).await;
    assert_eq!(record.state, ActionState::Failed, "{}", record.note);
    assert_eq!(desk.text(CHANGES[1].path).as_deref(), Some(THEIRS));
    desk.nothing_is_left_over();
}

impl OpenAgent {
    fn change_in(&self, project: &str, state: ActionState) -> String {
        let task = Task::new(ProjectId::new(project), "t");
        let target = Target::Project(ProjectPath::new("notes/plan.md").unwrap());
        let tool = Tool::classified("write_project_file", Class::Undoable);
        let action = Action::new(tool, target, "x");
        let added = self
            .store
            .add_action(LOCAL_WORKSPACE, &task, &action, false, "key:7", None);
        let id = added.unwrap().id;
        for next in [ActionState::Approved, ActionState::Running, state] {
            self.store
                .advance_action(LOCAL_WORKSPACE, &id, next, Some("key:7"), "")
                .unwrap();
        }
        std::fs::create_dir_all(self.copy(&id)).unwrap();
        std::fs::write(self.copy(&id).join("before"), OLD).unwrap();
        id
    }
}

#[tokio::test]
async fn copies_go_with_their_project_and_with_a_failed_change() {
    let desk = desk();
    let new = NewProject {
        name: "Another".into(),
        ..NewProject::default()
    };
    let project = desk
        .store
        .create_project(LOCAL_WORKSPACE, &new, "owner")
        .unwrap();
    let kept = desk.change(&CHANGES[0]).await.id;
    let deleted = desk.change_in(&project.id, ActionState::Done);
    let failed = desk.change_in(DEFAULT_PROJECT, ActionState::Failed);
    let of_another_workspace = desk.dir.path().join("changes/another/change/before");
    std::fs::create_dir_all(of_another_workspace.parent().unwrap()).unwrap();
    std::fs::write(&of_another_workspace, OLD).unwrap();
    desk.store
        .delete_project(LOCAL_WORKSPACE, &project.id)
        .unwrap();
    let refused = desk.undo(&deleted, "key:7", None);
    assert!(matches!(refused, Err(Error::NotFound(_))), "{refused:?}");
    assert!(desk.copy(&deleted).exists() && desk.copy(&failed).exists());

    let desk = desk.restarted();
    assert!(!desk.copy(&deleted).exists());
    assert!(!desk.copy(&failed).exists());
    assert!(of_another_workspace.exists());
    assert_eq!(desk.undone(&kept, None).state, ActionState::Done);
}

#[tokio::test]
async fn child_that_is_stopped_while_writing() {
    let (Ok(dir), Ok(step), Ok(change)) = (
        std::env::var(CHILD_FOLDER),
        std::env::var(CHILD_STEP),
        std::env::var(CHILD_CHANGE),
    ) else {
        return;
    };
    let root = PathBuf::from(dir);
    let reached = root.join("reached");
    let store = Arc::new(Store::open(&root.join("lumen.db")).unwrap());
    let changes = Changes::watched(&root, store, LOCAL_WORKSPACE, move |now| {
        if format!("{now:?}") == step {
            std::fs::write(&reached, "")?;
            std::thread::sleep(Duration::from_secs(60));
        }
        Ok(())
    });
    let agent = Agent::new(Arc::new(Secrets::in_memory()), Arc::new(changes));
    let folder = ProjectFolder::open(&root.join("project"), &[]).unwrap();
    let changes = Arc::clone(&agent.changes);
    let (tool, input) = CHANGES[change.parse::<usize>().unwrap()].call();
    let script = Script::new(vec![calls("", &[(tool, &input)])]);
    let (job, mut events) = job(Kit::new(Writer { folder, changes }.tools()).unwrap());
    let answering = async {
        while let Some(event) = events.recv().await {
            if let Event::Asked(pending) = event {
                let id = &pending.record.id;
                agent.answer(id, Answer::Once, "key:7").unwrap();
            }
        }
    };
    let _ = tokio::join!(agent.run(&script, job), answering);
}

#[test]
fn a_forced_stop_at_any_step_leaves_a_whole_file_that_can_be_undone() {
    for (number, change) in CHANGES.iter().enumerate() {
        for step in change.steps() {
            let dir = prepared();
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "agent::tests::writing::child_that_is_stopped_while_writing",
                ])
                .env(CHILD_FOLDER, dir.path())
                .env(CHILD_STEP, format!("{step:?}"))
                .env(CHILD_CHANGE, number.to_string())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            while !dir.path().join("reached").exists() {
                assert!(child.try_wait().unwrap().is_none(), "{step:?}");
                std::thread::sleep(Duration::from_millis(1));
            }
            child.kill().unwrap();
            child.wait().unwrap();

            let desk = OpenAgent::in_folder(dir);
            desk.nothing_is_left_over();
            let records = desk.records();
            assert_eq!(records[0].state, ActionState::Unknown);
            let id = &records[0].id;
            let now = desk.text(change.path);
            if step == Step::Finish {
                assert_eq!(now.as_deref(), change.after);
                assert_eq!(desk.undone(id, None).state, ActionState::Done);
                assert_eq!(desk.text(change.path).as_deref(), change.before);
            } else {
                assert_eq!(now.as_deref(), change.before, "{step:?}");
                assert!(desk.undo(id, "key:7", None).is_err());
            }
        }
    }
}
