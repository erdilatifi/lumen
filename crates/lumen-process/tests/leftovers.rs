#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use lumen_process::{Tree, stop_leftovers};

const ROLE: &str = "LEFTOVER_ROLE";

#[tokio::test]
async fn lumen() {
    if std::env::var(ROLE).is_err() {
        return;
    }
    let mut command = tokio::process::Command::new("sh");
    command.args(["-c", "sleep 300 & echo; echo pids $$ $!; wait"]);
    let _tree = Tree::spawn(&mut command, "run").unwrap();
    std::future::pending::<()>().await;
}

fn started() -> (Child, Vec<u32>) {
    let mut lumen = Command::new(std::env::current_exe().unwrap())
        .args(["lumen", "--exact", "--nocapture"])
        .env(ROLE, "lumen")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let programs = BufReader::new(lumen.stdout.take().unwrap())
        .lines()
        .map(Result::unwrap)
        .find_map(|line| {
            let pids = line.strip_prefix("pids ")?.split(' ');
            Some(pids.map(|pid| pid.parse().unwrap()).collect())
        })
        .unwrap();
    (lumen, programs)
}

fn runs(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|stat| !stat.rsplit_once(')').unwrap().1.starts_with(" Z"))
}

fn all_end(pids: &[u32]) -> bool {
    (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        !pids.iter().any(|&pid| runs(pid))
    })
}

#[test]
fn programs_of_a_lumen_that_was_ended_hard_are_stopped_and_others_are_not() {
    let (mut ended, left) = started();
    let (mut living, used) = started();
    ended.kill().unwrap();
    assert!(all_end(&[ended.id()]));
    let stayed = left.iter().all(|&pid| runs(pid));
    stop_leftovers();
    let stopped = all_end(&left);
    let untouched = used.iter().all(|&pid| runs(pid));
    ended.wait().unwrap();
    living.kill().unwrap();
    living.wait().unwrap();
    stop_leftovers();
    assert_eq!((left.len(), used.len()), (2, 2));
    assert!(stayed && stopped && untouched);
    assert!(all_end(&used));
}
