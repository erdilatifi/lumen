use std::fs::{File, TryLockError};
use std::io;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::logs::Logs;
use crate::rollback::{Kind, Rollback, State, Step, is_locked};
use crate::system;
use crate::update;

pub const ARGUMENT: &str = "--guard-update";
pub const FIRST_START: &str = "--first-start";
const WINDOW_LOCK: &str = "desktop.lock";
const GUARD_LOCK: &str = "guard.lock";
const LOG: &str = "guard.log";
const POLL: Duration = Duration::from_millis(200);
const GONE_FOR: Duration = Duration::from_secs(2);
const END_LIMIT: Duration = Duration::from_secs(60);
const TRIAL_LIMIT: Duration = Duration::from_secs(20 * 60);
const STARTS_OF_THE_NEW_VERSION: u32 = 3;
const TRIES: u32 = 10;
const BETWEEN_TRIES: Duration = Duration::from_secs(1);

pub enum Start {
    Normal(Option<State>),
    Trial(Trial),
    Leave,
    Stuck(String),
}

#[derive(Clone)]
pub struct Trial {
    back: Arc<Mutex<Rollback>>,
}

impl Trial {
    fn new(back: Rollback) -> Self {
        Self {
            back: Arc::new(Mutex::new(back)),
        }
    }

    pub fn undecided(&self) -> bool {
        self.when_undecided(|_| ()).is_some()
    }

    pub fn passed(&self) -> io::Result<()> {
        self.when_undecided(Rollback::keep).unwrap_or(Ok(()))
    }

    pub fn failed(&self) -> bool {
        self.when_undecided(|back| {
            let noted = back.step(Step::Returning);
            if noted.is_ok() && !is_guarded(back) {
                let _ = spawn(back);
            }
        })
        .is_some()
    }

    pub fn paused(&self) {
        self.when_undecided(|back| back.step(Step::Paused));
    }

    fn when_undecided<T>(&self, act: impl FnOnce(&Rollback) -> T) -> Option<T> {
        let back = self.back.lock().unwrap_or_else(PoisonError::into_inner);
        (back.state()?.step == Step::Trying).then(|| act(&back))
    }
}

pub fn hold_window(data: &Path) -> Option<File> {
    let lock = lock_file(&data.join(WINDOW_LOCK)).ok()?;
    lock.try_lock().ok()?;
    Some(lock)
}

pub fn at_start(data: &Path, first: bool, spawn: impl Fn(&Rollback) -> io::Result<()>) -> Start {
    let Ok(back) = Rollback::new(data) else {
        return Start::Normal(None);
    };
    back.tidy();
    let Some(state) = back.state() else {
        return Start::Normal(None);
    };
    let guarded = is_guarded(&back);
    if let Some(problem) = state.problem.clone().filter(|_| !guarded)
        && (state.next_waits() || !matches!(state.step, Step::Kept | Step::Returned))
    {
        return Start::Stuck(problem);
    }
    let ready = match state.step {
        Step::Kept if !state.next_waits() => return Start::Normal(None),
        Step::Returned => return Start::Normal(Some(state)),
        Step::Trying if guarded && first => return Start::Trial(Trial::new(back)),
        _ if guarded => return Start::Leave,
        Step::Prepared => back.step(Step::Returning),
        Step::Trying | Step::Paused | Step::Kept | Step::Returning => Ok(()),
    };
    match ready.and_then(|()| spawn(&back)) {
        Ok(()) => Start::Leave,
        Err(error) => Start::Stuck(error.to_string()),
    }
}

pub fn spawn(back: &Rollback) -> io::Result<()> {
    let state = back
        .state()
        .ok_or_else(|| io::Error::other("no update is being followed"))?;
    let guard = back.guard(state.kind);
    if state.kind == Kind::Nsis {
        system::run_at_next_login(Some((&guard, ARGUMENT, back.data())))?;
    }
    Command::new(guard)
        .arg(ARGUMENT)
        .arg(back.data())
        .current_dir(back.folder())
        .spawn()
        .map(drop)
}

pub fn try_again(data: &Path) -> io::Result<()> {
    let back = Rollback::new(data)?;
    back.change(|state| state.problem = None)?;
    spawn(&back)
}

pub fn run(data: &Path) -> io::Result<()> {
    let back = Rollback::new(data)?;
    let guard = lock_file(&back.folder().join(GUARD_LOCK))?;
    match guard.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(()),
        Err(TryLockError::Error(error)) => return Err(error),
    }
    let log = back.folder().join(LOG);
    let _ = std::fs::remove_file(&log);
    let note = |line: &str| {
        if let Ok(mut file) = Logs::append(&log) {
            let _ = io::Write::write_all(&mut file, format!("{line}\n").as_bytes());
        }
    };
    let installs = back.state().is_some_and(|state| state.kind == Kind::Nsis);
    if installs {
        let guard = back.guard(Kind::Nsis);
        if let Err(error) = system::run_at_next_login(Some((&guard, ARGUMENT, back.data()))) {
            note(&format!("no entry for the next login: {error}"));
        }
    }
    let ran = follow(&back, &note);
    if installs && ran.is_ok() {
        let _ = system::run_at_next_login(None);
    }
    if let Err(error) = &ran {
        note(&format!("stuck: {error}"));
        let problem = error.to_string();
        back.change(|state| state.problem = Some(problem))?;
        drop(guard);
        start(&back, false)?;
    }
    ran
}

fn follow(back: &Rollback, note: &impl Fn(&str)) -> io::Result<()> {
    let mut tried = false;
    loop {
        let state = back
            .state()
            .ok_or_else(|| io::Error::other("no update is being followed"))?;
        note(&format!("{:?}", state.step));
        match state.step {
            Step::Prepared => {
                wait_until_quiet(back)?;
                match install(&state) {
                    Ok(()) => back.step(Step::Trying)?,
                    Err(error) => {
                        note(&format!("not installed: {error}"));
                        back.step(Step::Returning)?;
                    }
                }
            }
            Step::Trying | Step::Paused => {
                wait_until_quiet(back)?;
                if !may_start(back)? {
                    note("the new version was started too often");
                    continue;
                }
                tried = true;
                match start(back, true) {
                    Ok(program) => watch(back, program)?,
                    Err(error) => note(&format!("not started: {error}")),
                }
                match back.state().map(|state| state.step) {
                    Some(Step::Trying) => back.step(Step::Returning)?,
                    Some(Step::Paused) => return Ok(()),
                    _ => {}
                }
            }
            Step::Returning => {
                wait_until_quiet(back)?;
                patiently(|| back.go_back())?;
            }
            Step::Returned => return start(back, false).map(drop),
            Step::Kept => {
                patiently(|| back.place_next(&state))?;
                if !tried {
                    start(back, false)?;
                }
                let _ = std::fs::remove_file(&state.package);
                return Ok(());
            }
        }
    }
}

fn may_start(back: &Rollback) -> io::Result<bool> {
    let mut may = false;
    back.change(|state| {
        may = state.starts_tried < STARTS_OF_THE_NEW_VERSION;
        if may {
            state.step = Step::Trying;
            state.starts_tried += 1;
        } else {
            state.step = Step::Returning;
        }
    })?;
    Ok(may)
}

fn install(state: &State) -> io::Result<()> {
    match state.kind {
        Kind::Appimage => update::stage(&state.package, &state.next(), &state.sha256),
        Kind::Nsis => {
            let _held = update::hold(&state.package, &state.sha256)?;
            let status = Command::new(&state.package)
                .args(["/P", "/UPDATE"])
                .status()?;
            if status.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "the installer ended with {status}"
                )))
            }
        }
    }
}

fn start(back: &Rollback, first: bool) -> io::Result<Child> {
    let state = back
        .state()
        .ok_or_else(|| io::Error::other("no update is being followed"))?;
    let mut command = if first {
        let mut next = Command::new(state.next());
        next.arg(FIRST_START);
        next
    } else {
        Command::new(state.starts())
    };
    command.current_dir(back.data()).spawn()
}

fn watch(back: &Rollback, mut program: Child) -> io::Result<()> {
    let started = Instant::now();
    let mut gone = None::<Instant>;
    loop {
        if back.state().is_none_or(|state| state.step != Step::Trying) {
            return Ok(());
        }
        match program.try_wait()? {
            Some(status) if !window_runs(back) => {
                let gone = gone.get_or_insert_with(Instant::now).elapsed();
                if !status.success() || gone > GONE_FOR {
                    return Ok(());
                }
            }
            _ => gone = None,
        }
        if started.elapsed() > TRIAL_LIMIT {
            program.kill()?;
            program.wait()?;
            return Ok(());
        }
        std::thread::sleep(POLL);
    }
}

fn wait_until_quiet(back: &Rollback) -> io::Result<()> {
    let asked = Instant::now();
    while window_runs(back) || back.data_in_use() {
        if asked.elapsed() > END_LIMIT {
            return Err(io::Error::other("another Lumen still uses the data"));
        }
        std::thread::sleep(POLL);
    }
    Ok(())
}

fn patiently(act: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let mut done = act();
    for _ in 1..TRIES {
        if done.is_ok() {
            break;
        }
        std::thread::sleep(BETWEEN_TRIES);
        done = act();
    }
    done
}

fn window_runs(back: &Rollback) -> bool {
    is_locked(&back.data().join(WINDOW_LOCK))
}

fn is_guarded(back: &Rollback) -> bool {
    is_locked(&back.folder().join(GUARD_LOCK))
}

fn lock_file(path: &Path) -> io::Result<File> {
    File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;

    use super::*;

    struct Update {
        root: PathBuf,
        back: Rollback,
    }

    impl Update {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("lumen-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("data")).unwrap();
            std::fs::write(root.join("Lumen.AppImage"), "old").unwrap();
            let back = Rollback::new(&root.join("data")).unwrap();
            let program = root.join("Lumen.AppImage");
            back.save(State::new("1.0.0", "2.0.0", Kind::Appimage, &program))
                .unwrap();
            Self { root, back }
        }

        fn guarded(&self) -> File {
            let lock = lock_file(&self.back.folder().join(GUARD_LOCK)).unwrap();
            lock.try_lock().unwrap();
            lock
        }

        fn start(&self) -> (&'static str, u32) {
            self.start_as(false)
        }

        fn start_as(&self, first: bool) -> (&'static str, u32) {
            let guards = Cell::new(0);
            let start = at_start(&self.root.join("data"), first, |_| {
                guards.set(guards.get() + 1);
                Ok(())
            });
            let what = match start {
                Start::Normal(None) => "normal",
                Start::Normal(Some(_)) => "returned",
                Start::Trial(_) => "trial",
                Start::Leave => "leave",
                Start::Stuck(_) => "stuck",
            };
            (what, guards.get())
        }

        fn step(&self) -> Step {
            self.back.state().unwrap().step
        }
    }

    impl Drop for Update {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn a_start_after_a_power_cut_hands_over_to_a_new_guard() {
        let update = Update::new("start");
        assert_eq!(update.start(), ("leave", 1));
        assert_eq!(update.step(), Step::Returning);
        for step in [Step::Trying, Step::Paused, Step::Returning] {
            update.back.step(step).unwrap();
            assert_eq!(update.start(), ("leave", 1), "{step:?}");
            assert_eq!(update.step(), step);
        }
        for (step, start) in [(Step::Kept, "normal"), (Step::Returned, "returned")] {
            update.back.step(step).unwrap();
            assert_eq!(update.start(), (start, 0));
        }
        update.back.forget().unwrap();
        assert_eq!(update.start(), ("normal", 0));
    }

    #[test]
    fn a_start_beside_a_guard_is_the_trial_or_waits() {
        let update = Update::new("beside");
        let _guard = update.guarded();
        for (step, start) in [
            (Step::Prepared, "leave"),
            (Step::Trying, "trial"),
            (Step::Returning, "leave"),
        ] {
            update.back.step(step).unwrap();
            assert_eq!(update.start_as(true), (start, 0));
            assert_eq!(update.start(), ("leave", 0));
        }
    }

    #[test]
    fn a_version_that_works_but_has_not_taken_its_place_is_put_there_first() {
        let update = Update::new("place");
        let next = update.back.state().unwrap().next();
        std::fs::write(&next, "new").unwrap();
        update.back.step(Step::Kept).unwrap();
        assert_eq!(update.start(), ("leave", 1));
        update
            .back
            .change(|state| state.problem = Some("no".into()))
            .unwrap();
        assert_eq!(update.start(), ("stuck", 0));
        update
            .back
            .place_next(&update.back.state().unwrap())
            .unwrap();
        let program = update.root.join("Lumen.AppImage");
        assert_eq!(std::fs::read_to_string(program).unwrap(), "new");
        assert_eq!(update.start(), ("normal", 0));
    }

    #[test]
    fn a_problem_is_shown_instead_of_starting_guards_for_ever() {
        let update = Update::new("problem");
        for step in [Step::Prepared, Step::Trying, Step::Returning] {
            update
                .back
                .change(|state| {
                    state.step = step;
                    state.problem = Some("no".into());
                })
                .unwrap();
            assert_eq!(update.start(), ("stuck", 0));
        }
    }

    #[test]
    fn a_new_version_that_never_finishes_its_start_is_given_up() {
        let update = Update::new("often");
        for step in [Step::Trying, Step::Paused, Step::Trying] {
            update.back.step(step).unwrap();
            assert!(may_start(&update.back).unwrap());
            assert_eq!(update.step(), Step::Trying);
        }
        update.back.step(Step::Paused).unwrap();
        assert!(!may_start(&update.back).unwrap());
        assert_eq!(update.step(), Step::Returning);
    }

    #[test]
    fn nothing_goes_back_once_the_new_version_was_found_to_work() {
        let update = Update::new("decided");
        let _guard = update.guarded();
        update.back.step(Step::Trying).unwrap();
        let trial = Trial::new(Rollback::new(update.back.data()).unwrap());
        assert!(trial.undecided());
        trial.passed().unwrap();
        assert!(!trial.undecided() && !trial.failed());
        trial.paused();
        assert_eq!(update.step(), Step::Kept);
    }

    #[test]
    fn a_failed_trial_goes_back_and_a_closed_one_is_tried_again() {
        let update = Update::new("failed");
        let _guard = update.guarded();
        update.back.step(Step::Trying).unwrap();
        let trial = Trial::new(Rollback::new(update.back.data()).unwrap());
        trial.paused();
        assert_eq!(update.step(), Step::Paused);
        update.back.step(Step::Trying).unwrap();
        assert!(trial.failed());
        assert_eq!(update.step(), Step::Returning);
    }
}
