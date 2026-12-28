use std::io::Write;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use lumen_server::repo::run::{Command, Ending, Limits, Runs};

const ROLE: &str = "PROGRAM_ROLE";
const BEAT: &str = "PROGRAM_BEAT";
const SECRET: &str = "LUMEN_TEST_SECRET";
const MARKED: &str = "marked-key-5521";

fn beat() -> ! {
    let path = std::env::var_os(BEAT).unwrap();
    loop {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        file.write_all(b".").unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn beating(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|file| file.len() > 0)
}

fn start_child(mut command: std::process::Command) {
    let child = command
        .args(["program", "--exact", "--nocapture"])
        .env(ROLE, "beat")
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let path = std::env::var_os(BEAT).unwrap();
    while !beating(Path::new(&path)) {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::mem::forget(child);
}

fn own() -> std::process::Command {
    std::process::Command::new(std::env::current_exe().unwrap())
}

#[test]
fn program() {
    match std::env::var(ROLE).as_deref() {
        Ok("beat") => beat(),
        Ok("parent that waits") => {
            start_child(own());
            beat()
        }
        Ok("parent that leaves") => start_child(own()),
        Ok("parent of another session") => {
            let mut detached = std::process::Command::new("setsid");
            detached.arg(std::env::current_exe().unwrap());
            start_child(detached);
        }
        Ok("loud") => {
            for mut out in [
                Box::new(std::io::stdout()) as Box<dyn Write>,
                Box::new(std::io::stderr()),
            ] {
                out.write_all(b"BEGIN").unwrap();
                for _ in 0..320 {
                    out.write_all(&[b'x'; 64 * 1024]).unwrap();
                }
                out.write_all(b"END").unwrap();
                out.flush().unwrap();
            }
            std::process::exit(0);
        }
        Ok("environment") => {
            println!();
            for (name, value) in std::env::vars() {
                println!("{name}={value}");
            }
            #[cfg(target_os = "linux")]
            println!(
                "parent: {:?}",
                std::fs::read(format!(
                    "/proc/{}/environ",
                    std::os::unix::process::parent_id()
                ))
                .map(|env| String::from_utf8_lossy(&env).into_owned())
            );
        }
        Ok("arguments") => {
            println!("{:?}", std::env::args().collect::<Vec<_>>());
            std::process::exit(7);
        }
        Ok(role) => panic!("unknown role {role}"),
        Err(_) => {}
    }
}

fn command(role: &str, dir: &Path) -> Command {
    let exe = std::env::current_exe().unwrap();
    Command {
        argv: [exe.to_str().unwrap(), "program", "--exact", "--nocapture"]
            .map(String::from)
            .to_vec(),
        dir: dir.to_path_buf(),
        env: vec![
            (ROLE.into(), role.into()),
            (BEAT.into(), dir.join("beat").display().to_string()),
        ],
    }
}

fn limits(time: Duration) -> Limits {
    Limits {
        time,
        ..Limits::default()
    }
}

const LONG: Duration = Duration::from_secs(60);

async fn assert_silent(dir: &Path) {
    let size = || std::fs::metadata(dir.join("beat")).unwrap().len();
    let before = size();
    assert!(before > 0);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(size(), before, "a program is still running");
}

#[tokio::test]
async fn an_endless_program_ends_at_its_time_limit() {
    let dir = tempfile::tempdir().unwrap();
    let runs = Runs::new(dir.path().join("runs"));
    let clock = Instant::now();
    let record = runs
        .run(
            &command("beat", dir.path()),
            limits(Duration::from_secs(1)),
            std::future::pending(),
        )
        .await
        .unwrap();
    assert_eq!(record.ending, Ending::TimedOut);
    assert!(record.duration_ms >= 1000);
    assert!(clock.elapsed() < Duration::from_secs(20));
    assert_silent(dir.path()).await;
}

#[tokio::test]
async fn a_stopped_run_ends_with_its_child_programs() {
    let dir = tempfile::tempdir().unwrap();
    let runs = Runs::new(dir.path().join("runs"));
    let beat = dir.path().join("beat");
    let stop = async {
        while !beating(&beat) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let record = runs
        .run(
            &command("parent that waits", dir.path()),
            limits(LONG),
            stop,
        )
        .await
        .unwrap();
    assert_eq!(record.ending, Ending::Stopped);
    assert_silent(dir.path()).await;
}

#[tokio::test]
async fn an_abandoned_run_ends_with_its_child_programs() {
    let dir = tempfile::tempdir().unwrap();
    let runs = Runs::new(dir.path().join("runs"));
    let command = command("parent that waits", dir.path());
    let run = runs.run(&command, limits(LONG), std::future::pending());
    let started = async {
        while !beating(&dir.path().join("beat")) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::select! {
        _ = run => panic!("the program ended by itself"),
        () = started => {}
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_silent(dir.path()).await;
}

#[tokio::test]
async fn child_programs_end_when_the_program_leaves_them_behind() {
    let mut roles = vec!["parent that leaves"];
    if cfg!(target_os = "linux") {
        roles.push("parent of another session");
    }
    for role in roles {
        let dir = tempfile::tempdir().unwrap();
        let runs = Runs::new(dir.path().join("runs"));
        let record = runs
            .run(
                &command(role, dir.path()),
                limits(LONG),
                std::future::pending(),
            )
            .await
            .unwrap();
        assert_eq!(record.ending, Ending::Exited { code: Some(0) }, "{role}");
        assert_silent(dir.path()).await;
    }
}

#[tokio::test]
async fn very_long_output_keeps_its_start_and_end() {
    let dir = tempfile::tempdir().unwrap();
    let runs = Runs::new(dir.path().join("runs"));
    let limits = Limits {
        time: LONG,
        output_bytes: 10_001,
    };
    let record = runs
        .run(&command("loud", dir.path()), limits, std::future::pending())
        .await
        .unwrap();
    assert_eq!(record.ending, Ending::Exited { code: Some(0) });
    for output in [&record.stdout, &record.stderr] {
        assert_eq!((output.first.len(), output.last.len()), (5_000, 5_001));
        assert!(output.first.contains("BEGIN"));
        assert!(output.last.ends_with("END"));
        assert!(output.dropped_bytes > 320 * 64 * 1024 - 10_001);
    }
    let stored = std::fs::metadata(dir.path().join(format!("runs/{}.json", record.id))).unwrap();
    assert!(stored.len() < 30_000);
}

#[tokio::test]
async fn a_program_does_not_see_the_environment_of_lumen() {
    if std::env::var(SECRET).is_err() {
        let own = own()
            .args(["a_program_does_not_see_the_environment_of_lumen", "--exact"])
            .env(SECRET, MARKED)
            .env("HOME", "/home/of-lumen")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&own.stdout);
        assert!(own.status.success(), "{said}");
        assert!(said.contains("1 passed"), "{said}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let runs = Runs::new(dir.path().join("runs"));
    let mut command = command("environment", dir.path());
    command.env.push(("GIVEN".into(), "on purpose".into()));
    let record = runs
        .run(&command, limits(LONG), std::future::pending())
        .await
        .unwrap();
    let seen = record.stdout.first;
    assert!(seen.contains("\nGIVEN=on purpose"), "{seen}");
    assert!(
        seen.contains("\nPATH=") || seen.contains("\nPath="),
        "{seen}"
    );
    #[cfg(target_os = "linux")]
    let seen = if rustix::process::geteuid().is_root() {
        seen.split("\nparent: ").next().unwrap().to_string()
    } else {
        seen
    };
    assert!(!seen.contains(MARKED) && !seen.contains(SECRET), "{seen}");
    assert!(!seen.contains("/home/of-lumen"), "{seen}");
}

#[tokio::test]
async fn the_result_is_stored_and_arguments_are_passed_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let runs = Runs::new(dir.path().join("runs"));
    let mut command = command("arguments", dir.path());
    let odd = ["$HOME; echo no", "a \"b\" c", "*", "%PATH% & exit"];
    command.argv.push("--skip".into());
    for arg in odd {
        command.argv.extend(["--skip".into(), arg.into()]);
    }
    command.argv.remove(command.argv.len() - 2 * odd.len() - 1);
    let record = runs
        .run(&command, limits(LONG), std::future::pending())
        .await
        .unwrap();
    assert_eq!(record.ending, Ending::Exited { code: Some(7) });
    for arg in odd {
        assert!(record.stdout.first.contains(&format!("{arg:?}")), "{arg}");
    }
    assert_eq!(runs.load(&record.id).unwrap(), record);
    assert!(runs.load("../x").is_err());
    let left: Vec<_> = std::fs::read_dir(dir.path().join("runs"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(left, [format!("{}.json", record.id)]);
}

#[tokio::test]
async fn a_program_that_cannot_start_is_a_stored_result() {
    let dir = tempfile::tempdir().unwrap();
    let runs = Runs::new(dir.path().join("runs"));
    let mut command = command("beat", dir.path());
    command.argv = vec!["no-such-program-here && echo".into()];
    let record = runs
        .run(&command, limits(LONG), std::future::pending())
        .await
        .unwrap();
    assert!(matches!(record.ending, Ending::NotStarted { .. }));
    assert_eq!(runs.load(&record.id).unwrap(), record);
    for argv in [vec![], vec![String::new()]] {
        command.argv = argv;
        assert!(
            runs.run(&command, limits(LONG), std::future::pending())
                .await
                .is_err()
        );
    }
}
