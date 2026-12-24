use std::sync::LazyLock;

use regex::Regex;

use super::path_target;

const EXTENSIONS: &[&str] = &[
    ".tsx", ".ts", ".jsx", ".js", ".mjs", ".cjs", ".mts", ".cts", ".py",
];

static FROM_PYTHON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^from\s+(\.*)\s*([\w.]*)\s+import\b").expect("python import regex")
});

static FROM_TYPESCRIPT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bfrom\s*["']([^"']+)["']"#).expect("import source regex"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Exact(String),
    Within(String),
}

pub fn by_path(language: Option<&str>) -> bool {
    matches!(language, Some("python" | "typescript"))
}

pub fn target(language: &str, uri: &str, declaration: &str) -> Option<Target> {
    match language {
        "python" => {
            let from = FROM_PYTHON.captures(declaration)?;
            let path = from[2].replace('.', "/");
            match from[1].len() {
                0 => Some(Target::Within(path)),
                dots => {
                    let relative = format!("{}{path}", "../".repeat(dots - 1));
                    Some(Target::Exact(path_target(uri, &relative)))
                }
            }
        }
        "typescript" => {
            let source = &FROM_TYPESCRIPT.captures(declaration)?[1];
            if source.starts_with('.') {
                return Some(Target::Exact(path_target(uri, stem(source))));
            }
            ["@/", "~/", "#/"]
                .iter()
                .find_map(|alias| source.strip_prefix(alias))
                .map(|path| Target::Within(stem(path).to_string()))
        }
        _ => None,
    }
}

pub fn renamed(
    files: &[(String, String)],
    language: &str,
    within: &Target,
    alias: &str,
) -> Option<(String, Target)> {
    let alias = regex::escape(alias);
    let pattern = match language {
        "python" => {
            format!(r"(?m)^from\s+[\w.]+\s+import\s+(?:\([^)]*?|[^\n(]*?)\b(\w+)\s+as\s+{alias}\b")
        }
        "typescript" => {
            format!(
                r#"\bexport\s+(?:type\s+)?\{{[^}}]*?\b(\w+)\s+as\s+{alias}\b[^}}]*\}}\s*from\s*["'][^"']+["']"#
            )
        }
        _ => return None,
    };
    let statement = Regex::new(&pattern).ok()?;
    files
        .iter()
        .filter(|(uri, _)| within.rank(uri).is_some())
        .find_map(|(uri, text)| {
            let found = statement.captures(text)?;
            Some((found[1].to_string(), target(language, uri, &found[0])?))
        })
}

fn stem(path: &str) -> &str {
    EXTENSIONS
        .iter()
        .find_map(|e| path.strip_suffix(e))
        .unwrap_or(path)
}

impl Target {
    pub fn rank(&self, uri: &str) -> Option<u8> {
        let uri = uri.replace('\\', "/");
        let file = stem(&uri);
        let file = ["/index", "/__init__"]
            .iter()
            .find_map(|entry| file.strip_suffix(entry))
            .unwrap_or(file);
        match self {
            Self::Exact(path) if file == path => Some(0),
            Self::Exact(path) => file
                .strip_prefix(path.as_str())
                .is_some_and(|rest| path.is_empty() || rest.starts_with('/'))
                .then_some(1),
            Self::Within(path) if path.is_empty() => None,
            Self::Within(path) => {
                let file = format!("/{file}/");
                let path = format!("/{path}/");
                match file.find(&path) {
                    Some(_) if file.ends_with(&path) => Some(0),
                    Some(_) => Some(1),
                    None => None,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exact(path: &str) -> Option<Target> {
        Some(Target::Exact(path.into()))
    }

    fn within(path: &str) -> Option<Target> {
        Some(Target::Within(path.into()))
    }

    #[test]
    fn python_modules_become_paths() {
        let from = |d: &str| target("python", "src/app/main.py", d);
        assert_eq!(from("from .model import run"), exact("src/app/model"));
        assert_eq!(from("from . import run"), exact("src/app"));
        assert_eq!(from("from ..core.io import run"), exact("src/core/io"));
        assert_eq!(from("from app.model import (\n  run)"), within("app/model"));
        assert_eq!(from("import app"), None);
    }

    #[test]
    fn typescript_sources_become_paths_and_packages_do_not() {
        let from = |d: &str| target("typescript", "web/src/app.tsx", d);
        assert_eq!(
            from("import { a } from './model.js';"),
            exact("web/src/model")
        );
        assert_eq!(from("export { a } from \"../lib\""), exact("web/lib"));
        assert_eq!(from("import a from \"@/lib/api\""), within("lib/api"));
        assert_eq!(from("import { useState } from \"react\""), None);
        assert_eq!(from("import x from \"@scope/lib\""), None);
    }

    #[test]
    fn a_file_is_ranked_before_the_files_below_it() {
        let exact = Target::Exact("src/model".into());
        for uri in ["src/model.ts", "src/model/index.ts", "src\\model.py"] {
            assert_eq!(exact.rank(uri), Some(0), "{uri}");
        }
        assert_eq!(exact.rank("src/model/tool.ts"), Some(1));
        assert_eq!(exact.rank("src/models.ts"), None);
        assert_eq!(exact.rank("other/src/model.ts"), None);
        let within = Target::Within("app/model".into());
        assert_eq!(within.rank("src/app/model/__init__.py"), Some(0));
        assert_eq!(within.rank("app/model/run.py"), Some(1));
        assert_eq!(within.rank("myapp/model.py"), None);
        assert_eq!(Target::Exact(String::new()).rank("a.py"), Some(1));
    }

    #[test]
    fn a_renamed_reexport_counts_only_in_the_imported_module() {
        let files = [
            ("other/index.ts", "export { wrong as launch } from './x';"),
            (
                "src/lib/index.ts",
                "export { a, start as launch, b } from './model';",
            ),
        ]
        .map(|(uri, text)| (uri.to_string(), text.to_string()));
        assert_eq!(
            renamed(
                &files,
                "typescript",
                &Target::Exact("src/lib".into()),
                "launch"
            ),
            Some(("start".into(), Target::Exact("src/lib/model".into())))
        );
        let python = [(
            "pkg/__init__.py".to_string(),
            "import os\nfrom .model import (\n    a,\n    start as launch,\n)\n".to_string(),
        )];
        assert_eq!(
            renamed(&python, "python", &Target::Within("pkg".into()), "launch"),
            Some(("start".into(), Target::Exact("pkg/model".into())))
        );
    }
}
