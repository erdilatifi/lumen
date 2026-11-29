use std::path::Path;

use lumen_certify::{
    CERTIFICATE_FILE, CertificateFile, CertifyError, Key, KeyEntry, MONITOR_FILE, Monitor,
    MonitorState, Preset, RunDir, Trial, Unmonitored, read_json, run_trial, write_json,
};

const DAY: i64 = 86_400_000;
const START: i64 = 1_790_000_000_000;

fn trial(unsupported: f64, seed: u64) -> Trial {
    Trial {
        preset: Preset::named("certified").expect("preset"),
        answers: 1000,
        unsupported,
        misses: [0.0, 0.0],
        seed,
    }
}

fn certified(root: &Path) -> (RunDir, CertificateFile) {
    run_trial(root, &trial(0.0, 11)).expect("trial");
    let certificate = CertificateFile::load(&root.join(CERTIFICATE_FILE)).expect("load");
    (RunDir::new(root), certificate)
}

fn batch(root: &Path, unsupported: f64, seed: u64) -> RunDir {
    run_trial(root, &trial(unsupported, seed)).expect("batch");
    let dir = RunDir::new(root);
    let path = dir.path("key.json");
    let mut key: Key = read_json(&path).expect("key");
    for entry in &mut key.entries {
        match entry {
            KeyEntry::Answer { request, .. } | KeyEntry::Control { request, .. } => {
                *request = format!("stream-{seed}-{request}");
            }
        }
    }
    write_json(&path, &key).expect("write key");
    dir
}

#[test]
fn init_states_the_delay_and_starts_unmonitored() {
    let root = tempfile::tempdir().expect("tempdir");
    let (_, certificate) = certified(root.path());
    let monitor = Monitor::init(&certificate, 10.0, START).expect("init");
    assert_eq!(monitor.null_mean, certificate.target);
    assert!(monitor.false_alarm_bound <= certificate.preset.delta);
    assert!((monitor.delay_days - monitor.window as f64 / 10.0).abs() < 1e-12);
    assert_eq!(
        monitor.state(START),
        MonitorState::Unmonitored(Unmonitored::NoLabels)
    );
}

#[test]
fn init_refuses_a_bad_label_rate() {
    let root = tempfile::tempdir().expect("tempdir");
    let (_, certificate) = certified(root.path());
    for rate in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            Monitor::init(&certificate, rate, START),
            Err(CertifyError::Monitor(_))
        ));
    }
}

#[test]
fn healthy_batches_stay_healthy_and_go_stale() {
    let root = tempfile::tempdir().expect("tempdir");
    let stream = tempfile::tempdir().expect("tempdir");
    let (run, certificate) = certified(root.path());
    let mut monitor = Monitor::init(&certificate, 100.0, START).expect("init");
    let added = monitor
        .add(&run, &batch(stream.path(), 0.0, 21), START + DAY)
        .expect("add")
        .clone();
    assert!(added.labels() > 0);
    assert!(added.outcomes.chars().all(|c| c == '0'));
    assert_eq!(monitor.state(START + DAY), MonitorState::Healthy);
    let late = START + DAY + (monitor.delay_days * DAY as f64) as i64 + DAY;
    assert!(matches!(
        monitor.state(late),
        MonitorState::Unmonitored(Unmonitored::Stale { .. })
    ));
    let path = root.path().join(MONITOR_FILE);
    monitor.save(&path).expect("save");
    assert_eq!(Monitor::load(&path).expect("load"), monitor);
}

#[test]
fn a_bad_stream_alarms_and_the_alarm_stands() {
    let root = tempfile::tempdir().expect("tempdir");
    let first = tempfile::tempdir().expect("tempdir");
    let second = tempfile::tempdir().expect("tempdir");
    let (run, certificate) = certified(root.path());
    let mut monitor = Monitor::init(&certificate, 100.0, START).expect("init");
    monitor
        .add(&run, &batch(first.path(), 0.5, 31), START + DAY)
        .expect("add");
    let alarm = monitor.alarm.clone().expect("alarm");
    assert!(alarm.label <= monitor.labels);
    assert!(monitor.e_value() >= monitor.alarm_e_value() || alarm.label < monitor.labels);
    monitor
        .add(&run, &batch(second.path(), 0.0, 32), START + 2 * DAY)
        .expect("add");
    assert_eq!(monitor.alarm, Some(alarm));
    assert_eq!(monitor.state(START + 400 * DAY), MonitorState::Alarm);
}

#[test]
fn add_refuses_reused_or_mismatched_batches() {
    let root = tempfile::tempdir().expect("tempdir");
    let stream = tempfile::tempdir().expect("tempdir");
    let (run, certificate) = certified(root.path());
    let mut monitor = Monitor::init(&certificate, 10.0, START).expect("init");
    let refused = |r: Result<_, CertifyError>| matches!(r, Err(CertifyError::Monitor(_)));
    assert!(refused(monitor.add(&run, &run, START + DAY).map(|_| ())));
    let overlapping = tempfile::tempdir().expect("tempdir");
    run_trial(overlapping.path(), &trial(0.0, 41)).expect("trial");
    assert!(refused(
        monitor
            .add(&run, &RunDir::new(overlapping.path()), START + DAY)
            .map(|_| ())
    ));
    let fresh = batch(stream.path(), 0.0, 42);
    assert!(refused(monitor.add(&run, &fresh, START - DAY).map(|_| ())));
    monitor.add(&run, &fresh, START + DAY).expect("add");
    assert!(refused(monitor.add(&run, &fresh, START + DAY).map(|_| ())));
}

#[test]
fn load_refuses_a_state_that_does_not_replay() {
    let root = tempfile::tempdir().expect("tempdir");
    let stream = tempfile::tempdir().expect("tempdir");
    let (run, certificate) = certified(root.path());
    let mut monitor = Monitor::init(&certificate, 10.0, START).expect("init");
    monitor
        .add(&run, &batch(stream.path(), 0.0, 51), START + DAY)
        .expect("add");
    monitor.flagged += 1;
    let path = root.path().join(MONITOR_FILE);
    monitor.save(&path).expect("save");
    assert!(matches!(
        Monitor::load(&path),
        Err(CertifyError::Monitor(_))
    ));
}

#[test]
fn bind_refuses_another_certificate() {
    let root = tempfile::tempdir().expect("tempdir");
    let (_, certificate) = certified(root.path());
    let mut monitor = Monitor::init(&certificate, 10.0, START).expect("init");
    monitor.bind(&certificate).expect("bind");
    monitor.certificate_sha256 = "0".repeat(64);
    assert!(matches!(
        monitor.bind(&certificate),
        Err(CertifyError::MonitorMismatch { .. })
    ));
}
