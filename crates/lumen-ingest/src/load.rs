use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use futures::StreamExt;
use lumen_core::types::{DocKind, SourceDoc};
use lumen_core::{Error, Result};
use url::Url;
use walkdir::WalkDir;

use crate::html;
use crate::pdf::{MAX_PDF_BYTES, is_pdf, pdf_text};

const MAX_FILE_BYTES: u64 = 1024 * 1024;
const FETCH_CONCURRENCY: usize = 8;
const SKIP_DIRS: &[&str] = &[
    "target",
    "node_modules",
    "dist",
    "build",
    "vendor",
    "__pycache__",
    ".venv",
];

#[derive(Debug, Default)]
pub struct Loaded {
    pub docs: Vec<SourceDoc>,
    pub skipped: Vec<String>,
}

impl From<Vec<SourceDoc>> for Loaded {
    fn from(docs: Vec<SourceDoc>) -> Self {
        Self {
            docs,
            skipped: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum IngestSource {
    Path(PathBuf),
    Git { url: String, rev: Option<String> },
    Urls(Vec<String>),
}

impl IngestSource {
    pub fn parse(input: &str) -> Self {
        let trimmed = input.trim_start_matches("git+");
        let (url, rev) = match trimmed.rsplit_once('#') {
            Some((u, r)) => (u, Some(r.to_string())),
            None => (trimmed, None),
        };
        if url.ends_with(".git") || url.starts_with("git@") || input.starts_with("git+") {
            return Self::Git {
                url: url.to_string(),
                rev,
            };
        }
        if input.starts_with("http://") || input.starts_with("https://") {
            return Self::Urls(vec![input.to_string()]);
        }
        Self::Path(PathBuf::from(input))
    }
}

pub fn classify(path: &Path) -> Option<(DocKind, Option<&'static str>)> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let kind = match ext.as_str() {
        "md" | "markdown" | "mdx" => (DocKind::Markdown, None),
        "html" | "htm" => (DocKind::Html, None),
        "txt" | "rst" | "adoc" | "pdf" => (DocKind::Text, None),
        "rs" => (DocKind::Code, Some("rust")),
        "py" => (DocKind::Code, Some("python")),
        "ts" | "tsx" => (DocKind::Code, Some("typescript")),
        "js" | "jsx" | "mjs" => (DocKind::Code, Some("javascript")),
        "go" => (DocKind::Code, Some("go")),
        "java" => (DocKind::Code, Some("java")),
        "c" | "h" | "cc" | "cpp" | "hpp" => (DocKind::Code, Some("c")),
        "toml" | "yaml" | "yml" => (DocKind::Code, Some("config")),
        _ => return None,
    };
    Some(kind)
}

pub fn normalise(uri: String, kind: DocKind, language: Option<&str>, raw: &str) -> SourceDoc {
    let raw = raw.replace("\r\n", "\n");
    let fallback_title = uri.rsplit('/').next().unwrap_or(&uri).to_string();
    let (text, title) = match kind {
        DocKind::Html => {
            let (text, title) = html::to_text(&raw);
            let title = title.or_else(|| first_heading(&text));
            (text, title)
        }
        DocKind::Markdown => {
            let title = first_heading(&raw);
            (raw, title)
        }
        _ => (raw, None),
    };
    SourceDoc {
        uri,
        title: title.unwrap_or(fallback_title),
        kind,
        language: language.map(String::from),
        text,
    }
}

pub fn supported(name: &str) -> bool {
    classify(Path::new(name)).is_some()
}

pub fn uploaded(name: &str, bytes: &[u8]) -> Result<Option<SourceDoc>> {
    let name = name
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != "." && *part != "..")
        .collect::<Vec<_>>()
        .join("/");
    let path = Path::new(&name);
    let Some((kind, language)) = classify(path) else {
        return Ok(None);
    };
    let text = if is_pdf(path) {
        pdf_text(bytes)?
    } else {
        String::from_utf8(bytes.to_vec())
            .map_err(|_| Error::Invalid(format!("{name} is not UTF-8 text")))?
    };
    Ok(Some(normalise(
        format!("upload/{name}"),
        kind,
        language,
        &text,
    )))
}

fn read_text(path: &Path) -> Result<String> {
    if is_pdf(path) {
        pdf_text(&std::fs::read(path)?)
    } else {
        Ok(std::fs::read_to_string(path)?)
    }
}

fn size_limit(path: &Path) -> u64 {
    if is_pdf(path) {
        MAX_PDF_BYTES
    } else {
        MAX_FILE_BYTES
    }
}

fn first_heading(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|t| t.trim().to_string())
}

fn hidden(entry: &walkdir::DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    entry.depth() > 0
        && (name.starts_with('.')
            || (entry.file_type().is_dir() && SKIP_DIRS.contains(&name.as_ref())))
}

pub fn load_dir(root: &Path, prefix: &str) -> Result<Vec<SourceDoc>> {
    if root.is_file() {
        let (kind, language) = classify(root)
            .ok_or_else(|| Error::Invalid(format!("unsupported file {}", root.display())))?;
        let raw = read_text(root)?;
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Ok(vec![normalise(
            format!("{prefix}{name}"),
            kind,
            language,
            &raw,
        )]);
    }
    let mut docs = Vec::new();
    for entry in WalkDir::new(root)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| !hidden(e))
    {
        let entry = entry.map_err(|e| Error::Io(std::io::Error::other(e.to_string())))?;
        if !entry.file_type().is_file()
            || entry.metadata().map(|m| m.len()).unwrap_or(u64::MAX) > size_limit(entry.path())
        {
            continue;
        }
        let Some((kind, language)) = classify(entry.path()) else {
            continue;
        };
        let Ok(raw) = read_text(entry.path()) else {
            continue;
        };
        let rel = entry.path().strip_prefix(root).unwrap_or(entry.path());
        let uri = format!("{prefix}{}", rel.to_string_lossy().replace('\\', "/"));
        docs.push(normalise(uri, kind, language, &raw));
    }
    Ok(docs)
}

pub fn clone_repo(url: &str, rev: Option<&str>, dest: &Path) -> Result<()> {
    if !(url.starts_with("https://") || url.starts_with("git@")) {
        return Err(Error::Invalid(
            "git sources must use https:// or ssh".into(),
        ));
    }
    std::fs::create_dir_all(dest)?;
    git(dest, &["init", "--quiet"])?;
    git(
        dest,
        &[
            "fetch",
            "--quiet",
            "--depth",
            "1",
            "--no-recurse-submodules",
            url,
            rev.unwrap_or("HEAD"),
        ],
    )?;
    git(dest, &["checkout", "--quiet", "FETCH_HEAD"])
}

fn git(dir: &Path, args: &[&str]) -> Result<()> {
    let status = Command::new("git")
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "protocol.file.allow=never",
        ])
        .args(args)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::Upstream(format!("git {} failed", args[0])))
    }
}

pub async fn load(
    source: &IngestSource,
    scratch: &Path,
    fetched: &(dyn Fn(usize, usize) + Sync),
) -> Result<Loaded> {
    match source {
        IngestSource::Path(path) => {
            let path = path.clone();
            let prefix = match path.file_name() {
                Some(name) if path.is_dir() => format!("{}/", name.to_string_lossy()),
                _ => String::new(),
            };
            tokio::task::spawn_blocking(move || load_dir(&path, &prefix))
                .await
                .map_err(|e| Error::Io(std::io::Error::other(e)))?
                .map(Loaded::from)
        }
        IngestSource::Git { url, rev } => {
            let name = url
                .trim_end_matches(".git")
                .rsplit('/')
                .next()
                .unwrap_or("repo")
                .to_string();
            let dest = scratch.join(format!("git-{}-{}", name, lumen_core::now_ms()));
            let (url, rev, dest2) = (url.clone(), rev.clone(), dest.clone());
            let docs = tokio::task::spawn_blocking(move || {
                clone_repo(&url, rev.as_deref(), &dest2)?;
                load_dir(&dest2, &format!("{name}/"))
            })
            .await
            .map_err(|e| Error::Io(std::io::Error::other(e)))?;
            let _ = std::fs::remove_dir_all(&dest);
            docs.map(Loaded::from)
        }
        IngestSource::Urls(urls) => load_urls(urls, fetched).await,
    }
}

fn canonical_url(raw: &str) -> String {
    match Url::parse(raw.trim()) {
        Ok(mut url) => {
            url.set_fragment(None);
            url.to_string()
        }
        Err(_) => raw.trim().to_string(),
    }
}

async fn load_urls(urls: &[String], fetched: &(dyn Fn(usize, usize) + Sync)) -> Result<Loaded> {
    let mut seen = HashSet::new();
    let unique: Vec<String> = urls
        .iter()
        .map(|u| canonical_url(u))
        .filter(|u| seen.insert(u.clone()))
        .collect();
    let total = unique.len();
    let mut pages = Vec::with_capacity(total);
    let mut stream = futures::stream::iter(unique)
        .map(|url| async move {
            let mut page = crate::net::fetch_public(&url).await;
            if matches!(page, Err(Error::Upstream(_))) {
                page = crate::net::fetch_public(&url).await;
            }
            (url, page)
        })
        .buffered(FETCH_CONCURRENCY);
    while let Some(page) = stream.next().await {
        pages.push(page);
        fetched(pages.len(), total);
    }
    let mut loaded = Loaded::default();
    for (url, page) in pages {
        match page {
            Ok((content_type, body)) => {
                let kind = if content_type.contains("html") {
                    DocKind::Html
                } else if url.ends_with(".md") {
                    DocKind::Markdown
                } else {
                    DocKind::Text
                };
                loaded.docs.push(normalise(url, kind, None, &body));
            }
            Err(e) => loaded.skipped.push(format!("{url} ({e})")),
        }
    }
    if loaded.docs.is_empty() && !loaded.skipped.is_empty() {
        return Err(Error::Upstream(format!(
            "no page could be fetched: {}",
            loaded.skipped.join("; ")
        )));
    }
    Ok(loaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_folder_with_relative_uris_and_skips_hidden() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("guide")).unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::create_dir_all(dir.path().join("target")).unwrap();
        std::fs::write(dir.path().join("guide/intro.md"), "# Intro\r\n\r\nHello").unwrap();
        std::fs::write(dir.path().join("lib.rs"), "fn a() {}").unwrap();
        std::fs::write(dir.path().join(".git/config"), "x").unwrap();
        std::fs::write(dir.path().join("target/out.md"), "# no").unwrap();
        std::fs::write(dir.path().join("image.png"), "x").unwrap();
        let docs = load_dir(dir.path(), "").unwrap();
        let uris: Vec<&str> = docs.iter().map(|d| d.uri.as_str()).collect();
        assert_eq!(uris, ["guide/intro.md", "lib.rs"]);
        assert_eq!(docs[0].title, "Intro");
        assert_eq!(docs[0].text, "# Intro\n\nHello");
        assert_eq!(docs[1].language.as_deref(), Some("rust"));
    }

    #[test]
    fn uploaded_files_keep_safe_relative_names_and_skip_unknown_types() {
        let doc = uploaded("..\\notes/./guide.md", b"# Guide\r\nText")
            .unwrap()
            .unwrap();
        assert_eq!(doc.uri, "upload/notes/guide.md");
        assert_eq!(doc.title, "Guide");
        assert_eq!(doc.text, "# Guide\nText");
        assert!(uploaded("photo.png", b"x").unwrap().is_none());
        assert!(uploaded("notes.txt", &[0xff, 0xfe]).is_err());
    }

    #[test]
    fn pdfs_are_read_for_text_in_uploads_and_folders() {
        let pdf = crate::pdf::sample(&["Borrowing rules"]);
        let doc = uploaded("book.PDF", &pdf).unwrap().unwrap();
        assert_eq!(doc.uri, "upload/book.PDF");
        assert!(doc.text.contains("Borrowing rules"));
        assert!(uploaded("broken.pdf", b"%PDF-1.4 nope").is_err());

        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("guide.pdf"), &pdf).unwrap();
        std::fs::write(dir.path().join("scan.pdf"), b"not a pdf").unwrap();
        let docs = load_dir(dir.path(), "").unwrap();
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].uri, "guide.pdf");
        assert!(docs[0].text.contains("Borrowing rules"));
    }

    #[tokio::test]
    async fn names_every_page_that_could_not_be_fetched() {
        let urls = vec![
            "http://127.0.0.1:9/a".to_string(),
            "http://127.0.0.1:9/a#x".into(),
        ];
        let err = load_urls(&urls, &|_, _| {}).await.unwrap_err().to_string();
        assert!(err.contains("http://127.0.0.1:9/a ("), "{err}");
        assert_eq!(err.matches("127.0.0.1").count(), 2, "{err}");
    }

    #[test]
    fn parses_source_kinds() {
        assert!(
            matches!(IngestSource::parse("https://github.com/a/b.git#v1"), IngestSource::Git { rev: Some(r), .. } if r == "v1")
        );
        assert!(matches!(
            IngestSource::parse("https://example.com/page"),
            IngestSource::Urls(_)
        ));
        assert_eq!(
            canonical_url(" https://docs.python.org/3/tutorial/../glossary.html#term-x"),
            "https://docs.python.org/3/glossary.html"
        );
        assert!(matches!(
            IngestSource::parse("./docs"),
            IngestSource::Path(_)
        ));
    }
}
