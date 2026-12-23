use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const FOLDER: &str = "crashes";
const KEPT: usize = 20;

pub fn record_panics(data_dir: &Path, program: &'static str) {
    let data_dir = data_dir.to_path_buf();
    let earlier = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let place = panic.location().map_or_else(
            || "an unknown place".to_string(),
            |at| format!("{}:{}", within_project(at.file()), at.line()),
        );
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let _ = write(
            &data_dir,
            program,
            &format!("panic at {place} in thread {name}"),
        );
        earlier(panic);
    }));
}

pub fn write(data_dir: &Path, program: &str, what: &str) -> io::Result<()> {
    let folder = data_dir.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let report = format!(
        "program: {program}\nversion: {}\nsystem: {} {}\nwhat: {what}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    let name = format!("{:020}-{program}.txt", since.as_nanos());
    fs::write(folder.join(name), report)?;
    drop_oldest(&folder)
}

fn drop_oldest(folder: &Path) -> io::Result<()> {
    let mut reports: Vec<PathBuf> = fs::read_dir(folder)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|kind| kind == "txt"))
        .collect();
    reports.sort();
    let spare = reports.len().saturating_sub(KEPT);
    for report in &reports[..spare] {
        fs::remove_file(report)?;
    }
    Ok(())
}

fn within_project(file: &str) -> String {
    let parts: Vec<&str> = file.split(['/', '\\']).collect();
    let from = parts
        .iter()
        .rposition(|part| *part == "src" || *part == "tests")
        .map_or(parts.len() - 1, |at| at.saturating_sub(1));
    parts[from..].join("/")
}
