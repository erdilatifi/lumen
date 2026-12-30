use std::path::{Path, PathBuf};

use lumen_core::{Error, Result};
use serde::Serialize;
use utoipa::ToSchema;

use super::worktree::git;

const MAX_MANIFEST_BYTES: u64 = 1 << 20;
const SCRIPTS: [&str; 3] = ["build", "test", "lint"];
const RUNNERS: [(&str, &str); 4] = [
    ("pnpm-lock.yaml", "pnpm"),
    ("yarn.lock", "yarn"),
    ("bun.lock", "bun"),
    ("bun.lockb", "bun"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct SuggestedCommand {
    pub argv: Vec<String>,
    pub found_in: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkout {
    pub path: PathBuf,
    pub main_branch: String,
}

pub fn checkout(path: &Path, main_branch: Option<&str>) -> Result<Checkout> {
    if !path.is_absolute() || !path.is_dir() {
        return Err(Error::Invalid(format!(
            "{} is not the full path of a folder",
            path.display()
        )));
    }
    let top = git(path, &["rev-parse", "--show-toplevel"], "")
        .map_err(|_| Error::Invalid(format!("{} is not a git checkout", path.display())))?;
    let top = PathBuf::from(top);
    let main_branch = match main_branch {
        Some(name) => {
            let full = format!("refs/heads/{name}");
            git(&top, &["show-ref", "--verify", "--quiet", &full], "")
                .map_err(|_| Error::Invalid(format!("there is no branch '{name}'")))?;
            name.to_string()
        }
        None => git(&top, &["symbolic-ref", "--quiet", "--short", "HEAD"], "")
            .map_err(|_| Error::Invalid("no branch is checked out; name the main one".into()))?,
    };
    Ok(Checkout {
        path: top,
        main_branch,
    })
}

pub fn suggested(root: &Path) -> Vec<SuggestedCommand> {
    let mut found = Vec::new();
    cargo(root, &mut found);
    node(root, &mut found);
    python(root, &mut found);
    found
}

fn suggest(found: &mut Vec<SuggestedCommand>, found_in: &str, argv: &[&str]) {
    found.push(SuggestedCommand {
        argv: argv.iter().map(|a| (*a).to_string()).collect(),
        found_in: found_in.to_string(),
    });
}

fn manifest(root: &Path, name: &str) -> Option<String> {
    let path = root.join(name);
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn cargo(root: &Path, found: &mut Vec<SuggestedCommand>) {
    if manifest(root, "Cargo.toml").is_some() {
        suggest(found, "Cargo.toml", &["cargo", "build"]);
        suggest(found, "Cargo.toml", &["cargo", "test"]);
    }
}

fn node(root: &Path, found: &mut Vec<SuggestedCommand>) {
    let Some(package) = manifest(root, "package.json")
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    else {
        return;
    };
    let runner = RUNNERS
        .iter()
        .find(|(lock, _)| root.join(lock).is_file())
        .map_or("npm", |(_, runner)| runner);
    for script in SCRIPTS {
        if package["scripts"][script].is_string() {
            suggest(found, "package.json", &[runner, "run", script]);
        }
    }
}

fn python(root: &Path, found: &mut Vec<SuggestedCommand>) {
    let Some(project) = manifest(root, "pyproject.toml") else {
        return;
    };
    let through: &[&str] = if root.join("uv.lock").is_file() {
        &["uv", "run"]
    } else {
        &[]
    };
    let has = |table: &str| project.lines().any(|line| line.trim().starts_with(table));
    let tools: [(bool, &[&str]); 3] = [
        (
            has("[tool.pytest") || project.contains("\"pytest"),
            &["pytest"],
        ),
        (has("[tool.ruff"), &["ruff", "check", "."]),
        (has("[tool.mypy"), &["mypy", "."]),
    ];
    for (_, tool) in tools.iter().filter(|(used, _)| *used) {
        suggest(found, "pyproject.toml", &[through, tool].concat());
    }
}
