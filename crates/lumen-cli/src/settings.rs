use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Text,
    Count,
    Profile,
    Accel,
    Flag,
    Days,
    Tokens,
}

const KEYS: [(&str, &str, Kind); 20] = [
    ("profile", "LUMEN_PROFILE", Kind::Profile),
    ("accel", "LUMEN_ACCEL", Kind::Accel),
    ("data_dir", "LUMEN_DATA_DIR", Kind::Text),
    ("configs_dir", "LUMEN_CONFIGS_DIR", Kind::Text),
    ("pipeline", "LUMEN_PIPELINE", Kind::Text),
    ("llm_provider", "LUMEN_LLM_PROVIDER", Kind::Text),
    ("host", "LUMEN_HOST", Kind::Text),
    ("cpu_budget", "LUMEN_CPU_BUDGET", Kind::Count),
    ("onnx_threads", "LUMEN_ONNX_THREADS", Kind::Count),
    (
        "learning.capture_verify",
        "LUMEN_LEARNING_CAPTURE_VERIFY",
        Kind::Flag,
    ),
    ("learning.adapter", "LUMEN_LEARNING_ADAPTER", Kind::Flag),
    ("learning.catch_up", "LUMEN_LEARNING_CATCH_UP", Kind::Flag),
    ("learning.explore", "LUMEN_LEARNING_EXPLORE", Kind::Flag),
    (
        "learning.project_ranking",
        "LUMEN_LEARNING_PROJECT_RANKING",
        Kind::Flag,
    ),
    ("learning.display", "LUMEN_LEARNING_DISPLAY", Kind::Flag),
    (
        "learning.check_again",
        "LUMEN_LEARNING_CHECK_AGAIN",
        Kind::Flag,
    ),
    (
        "learning.retention_days",
        "LUMEN_LEARNING_RETENTION_DAYS",
        Kind::Days,
    ),
    ("proxy.collections", "LUMEN_PROXY_COLLECTIONS", Kind::Text),
    (
        "proxy.max_passages",
        "LUMEN_PROXY_MAX_PASSAGES",
        Kind::Count,
    ),
    (
        "proxy.budget_tokens",
        "LUMEN_PROXY_BUDGET_TOKENS",
        Kind::Tokens,
    ),
    ("proxy.on_not_found", "LUMEN_PROXY_ON_NOT_FOUND", Kind::Text),
];

pub const SECRETS: [&str; 2] = ["LUMEN_UPSTREAM_API_KEY", "LUMEN_PROXY_TOKEN"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Flag,
    Env,
    File,
    Dotenv,
    Auto,
    Default,
}

impl Source {
    fn label(self) -> &'static str {
        match self {
            Source::Flag => "flag",
            Source::Env => "env",
            Source::File => "lumen.toml",
            Source::Dotenv => ".env",
            Source::Auto => "auto",
            Source::Default => "default",
        }
    }
}

pub struct Settings {
    pub file: Option<PathBuf>,
    sources: BTreeMap<&'static str, Source>,
    flags: BTreeMap<&'static str, String>,
}

enum Scalar {
    Text(String),
    Int(i64),
    Bool(bool),
}

pub fn parse(text: &str) -> Result<Vec<(&'static str, String)>> {
    let mut pairs: Vec<(&'static str, String)> = Vec::new();
    for (index, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = index + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') {
            bail!("line {line}: tables are not supported");
        }
        let Some((key, rest)) = trimmed.split_once('=') else {
            bail!("line {line}: expected key = value");
        };
        let key = key.trim();
        let pair = scalar(rest.trim())
            .and_then(|value| entry(key, value))
            .map_err(|e| anyhow!("line {line}: key `{key}`: {e}"))?;
        if pairs.iter().any(|(variable, _)| *variable == pair.0) {
            bail!("line {line}: key `{key}`: duplicate key");
        }
        pairs.push(pair);
    }
    Ok(pairs)
}

fn scalar(text: &str) -> Result<Scalar, String> {
    let Some(body) = text.strip_prefix('"') else {
        let bare = text.split_once('#').map_or(text, |(value, _)| value).trim();
        return match bare {
            "true" => Ok(Scalar::Bool(true)),
            "false" => Ok(Scalar::Bool(false)),
            _ => bare
                .parse::<i64>()
                .map(Scalar::Int)
                .map_err(|_| "expected a quoted string, an integer, true or false".into()),
        };
    };
    let mut out = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let rest = chars.as_str().trim();
                if rest.is_empty() || rest.starts_with('#') {
                    return Ok(Scalar::Text(out));
                }
                return Err(format!("unexpected `{rest}` after the string"));
            }
            '\\' => match chars.next() {
                Some(escaped @ ('\\' | '"')) => out.push(escaped),
                _ => return Err("only \\\\ and \\\" escapes are supported".into()),
            },
            c => out.push(c),
        }
    }
    Err("unterminated string".into())
}

fn entry(key: &str, value: Scalar) -> Result<(&'static str, String), String> {
    if key.ends_with("_key") || key.ends_with("_token") {
        return Err(
            "secrets do not belong in lumen.toml; set the variable in the environment".into(),
        );
    }
    let Some(&(_, variable, kind)) = KEYS.iter().find(|(name, _, _)| *name == key) else {
        let names: Vec<&str> = KEYS.iter().map(|(name, _, _)| *name).collect();
        return Err(format!("unknown key; expected one of {}", names.join(", ")));
    };
    let text = match (kind, value) {
        (Kind::Count, Scalar::Int(n)) if (1..=256).contains(&n) => n.to_string(),
        (Kind::Count, Scalar::Int(_)) => return Err("must be between 1 and 256".into()),
        (Kind::Count, _) => return Err("expected an integer".into()),
        (Kind::Flag, Scalar::Bool(b)) => b.to_string(),
        (Kind::Flag, _) => return Err("expected true or false".into()),
        (Kind::Tokens, Scalar::Int(n)) if (64..=32_000).contains(&n) => n.to_string(),
        (Kind::Tokens, Scalar::Int(_)) => return Err("must be between 64 and 32000".into()),
        (Kind::Tokens, _) => return Err("expected an integer".into()),
        (Kind::Days, Scalar::Int(n)) if (0..=36_500).contains(&n) => n.to_string(),
        (Kind::Days, Scalar::Int(_)) => return Err("must be between 0 and 36500".into()),
        (Kind::Days, _) => return Err("expected an integer".into()),
        (Kind::Profile, Scalar::Text(t)) if lumen_models::Profile::parse(&t).is_some() => t,
        (Kind::Profile, Scalar::Text(_)) => {
            return Err("expected lite, standard, workstation or server".into());
        }
        (Kind::Accel, Scalar::Text(t)) if lumen_models::AcceleratorKind::parse(&t).is_some() => t,
        (Kind::Accel, Scalar::Text(_)) => return Err("expected none or cuda".into()),
        (Kind::Text, Scalar::Text(t)) => t,
        (_, Scalar::Int(_) | Scalar::Bool(_)) => return Err("expected a quoted string".into()),
    };
    Ok((variable, text))
}

fn variable_set(variable: &str) -> bool {
    std::env::var_os(variable).is_some_and(|v| !v.is_empty())
}

pub fn load(named: Option<&Path>, flags: &[(&'static str, String)]) -> Result<Settings> {
    let mut sources = BTreeMap::new();
    for (_, variable, _) in KEYS {
        if variable_set(variable) {
            sources.insert(variable, Source::Env);
        }
    }
    for (variable, _) in flags {
        sources.insert(*variable, Source::Flag);
    }
    let named = named
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os("LUMEN_CONFIG").map(PathBuf::from));
    let file = match named {
        Some(path) if !path.is_file() => bail!("{}: no such config file", path.display()),
        Some(path) => Some(path),
        None => Some(PathBuf::from("lumen.toml")).filter(|p| p.is_file()),
    };
    if let Some(path) = &file {
        let text = std::fs::read_to_string(path)?;
        let pairs = parse(&text).map_err(|e| anyhow!("{}: {e}", path.display()))?;
        for (variable, value) in pairs {
            if !sources.contains_key(variable) {
                unsafe { std::env::set_var(variable, value) };
                sources.insert(variable, Source::File);
            }
        }
    }
    Ok(Settings {
        file,
        sources,
        flags: flags.iter().cloned().collect(),
    })
}

impl Settings {
    pub fn mark_dotenv(&mut self) {
        for (_, variable, _) in KEYS {
            if !self.sources.contains_key(variable) && variable_set(variable) {
                self.sources.insert(variable, Source::Dotenv);
            }
        }
    }

    fn source(&self, variable: &str) -> Source {
        match self.sources.get(variable) {
            Some(&source) => source,
            None if variable == "LUMEN_PROFILE" || variable == "LUMEN_ACCEL" => Source::Auto,
            None => Source::Default,
        }
    }

    pub fn report(&self) -> Value {
        let system = lumen_models::system();
        let keys: Vec<Value> = KEYS
            .iter()
            .map(|&(key, variable, _)| {
                let value = match (key, self.flags.get(variable), std::env::var(variable)) {
                    ("profile", _, _) => Some(system.profile.name().to_string()),
                    ("accel", _, _) => Some(system.accelerator.kind.name().to_string()),
                    (_, Some(flag), _) => Some(flag.clone()),
                    (_, None, Ok(v)) if !v.is_empty() => Some(v),
                    _ => None,
                };
                json!({ "key": key, "variable": variable, "value": value, "source": self.source(variable).label() })
            })
            .collect();
        let secrets: Vec<Value> = SECRETS
            .iter()
            .map(|&variable| json!({ "variable": variable, "set": variable_set(variable) }))
            .collect();
        json!({
            "file": self.file.as_ref().map(|p| p.display().to_string()),
            "keys": keys,
            "secrets": secrets,
        })
    }

    pub fn show(&self, as_json: bool) -> Result<()> {
        let report = self.report();
        if as_json {
            println!("{}", serde_json::to_string_pretty(&report)?);
            return Ok(());
        }
        println!("config file: {}", report["file"].as_str().unwrap_or("none"));
        for key in report["keys"].as_array().into_iter().flatten() {
            println!(
                "{:<24} {:<28} {}",
                key["key"].as_str().unwrap_or_default(),
                key["value"].as_str().unwrap_or("-"),
                key["source"].as_str().unwrap_or_default()
            );
        }
        for secret in report["secrets"].as_array().into_iter().flatten() {
            let state = if secret["set"].as_bool() == Some(true) {
                "set"
            } else {
                "unset"
            };
            println!(
                "{:<28} {state}",
                secret["variable"].as_str().unwrap_or_default()
            );
        }
        Ok(())
    }
}

pub fn template(profile: lumen_models::Profile) -> String {
    let mut text = format!("profile = \"{}\"\n", profile.name());
    for (key, value) in [
        ("data_dir", "\".lumen\""),
        ("pipeline", "\"default\""),
        ("host", "\"127.0.0.1\""),
    ] {
        text.push_str(&format!("# {key} = {value}\n"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> String {
        parse(text).err().map(|e| e.to_string()).unwrap_or_default()
    }

    #[test]
    fn parses_the_subset() {
        let text = "\u{feff}# lumen\r\nprofile = \"lite\"  # here\r\n\r\ndata_dir = \"C:\\\\lumen \\\"x\\\"\"\ncpu_budget = 4 # cores\n";
        let pairs = parse(text).unwrap();
        assert_eq!(
            pairs,
            vec![
                ("LUMEN_PROFILE", "lite".to_string()),
                ("LUMEN_DATA_DIR", "C:\\lumen \"x\"".to_string()),
                ("LUMEN_CPU_BUDGET", "4".to_string()),
            ]
        );
    }

    #[test]
    fn rejects_bad_files_with_line_and_key() {
        assert!(error("colour = \"red\"").contains("line 1: key `colour`: unknown key"));
        assert!(
            error("\ncpu_budget = \"4\"").contains("line 2: key `cpu_budget`: expected an integer")
        );
        assert!(error("onnx_threads = 0").contains("between 1 and 256"));
        assert!(error("host = 1").contains("expected a quoted string"));
        assert!(error("profile = \"huge\"").contains("expected lite"));
        assert!(error("host = \"a\"\nhost = \"b\"").contains("line 2: key `host`: duplicate"));
        assert!(error("upstream_api_key = \"sk\"").contains("secrets do not belong"));
        assert!(error("proxy_token = \"t\"").contains("secrets do not belong"));
        assert!(error("[server]").contains("tables are not supported"));
        assert!(error("host = \"a\\n\"").contains("escapes"));
        assert!(error("host = \"a").contains("unterminated"));
        assert!(error("host").contains("expected key = value"));
        assert!(error("learning.capture_verify = 1").contains("expected true or false"));
        assert!(error("learning.retention_days = -1").contains("between 0 and 36500"));
        assert_eq!(
            parse("learning.capture_verify = false\nlearning.retention_days = 7").unwrap(),
            vec![
                ("LUMEN_LEARNING_CAPTURE_VERIFY", "false".to_string()),
                ("LUMEN_LEARNING_RETENTION_DAYS", "7".to_string()),
            ]
        );
    }
}
