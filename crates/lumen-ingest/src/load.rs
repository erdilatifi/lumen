use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use futures::StreamExt;
use ignore::{DirEntry, WalkBuilder};
use lumen_core::temporal::Validity;
use lumen_core::types::{DocKind, SourceDoc};
use lumen_core::{Error, Result};
use url::Url;

use crate::docx::{MAX_DOCX_BYTES, docx_text, is_docx};
use crate::html;
use crate::pdf::{MAX_PDF_BYTES, is_pdf, pdf_text};

const CLONE_PREFIX: &str = "git-";
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const FETCH_CONCURRENCY: usize = 8;
pub(crate) const SKIP_DIRS: &[&str] = &[
    "target",
    "node_modules",
    "dist",
    "build",
    "vendor",
    "__pycache__",
    ".venv",
];

pub type Docs = Box<dyn Iterator<Item = std::result::Result<SourceDoc, String>> + Send>;

pub struct Loaded {
    pub docs: Docs,
    pub total: usize,
    pub skipped: Vec<String>,
    pub validity: Validity,
    pub dated: HashMap<String, Validity>,
}

impl Default for Loaded {
    fn default() -> Self {
        Vec::new().into()
    }
}

impl From<Vec<SourceDoc>> for Loaded {
    fn from(docs: Vec<SourceDoc>) -> Self {
        Self {
            total: docs.len(),
            docs: Box::new(docs.into_iter().map(Ok)),
            skipped: Vec::new(),
            validity: Validity::default(),
            dated: HashMap::new(),
        }
    }
}

struct ClonedRepo {
    docs: Docs,
    dir: PathBuf,
    held: Option<File>,
}

impl Iterator for ClonedRepo {
    type Item = std::result::Result<SourceDoc, String>;

    fn next(&mut self) -> Option<Self::Item> {
        self.docs.next()
    }
}

impl Drop for ClonedRepo {
    fn drop(&mut self) {
        remove_clone(&self.dir, self.held.take());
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
        "md" | "markdown" | "mdx" | "docx" => (DocKind::Markdown, None),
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
    let raw = lumen_core::text::normalize(raw);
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
    } else if is_docx(path) {
        docx_text(bytes)?
    } else {
        decode_text(bytes).ok_or_else(|| Error::Invalid(format!("{name} is not a text file")))?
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
    } else if is_docx(path) {
        docx_text(&std::fs::read(path)?)
    } else {
        decode_text(&std::fs::read(path)?)
            .ok_or_else(|| Error::Invalid("not a text file".to_string()))
    }
}

const CP1252_HIGH: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

pub fn decode_text(bytes: &[u8]) -> Option<String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if let Some(units) = utf16_units(bytes) {
        return Some(String::from_utf16_lossy(&units));
    }
    if bytes.contains(&0) {
        return None;
    }
    Some(match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes
            .iter()
            .map(|&b| match b {
                0x80..=0x9F => CP1252_HIGH[usize::from(b - 0x80)],
                _ => char::from(b),
            })
            .collect(),
    })
}

fn utf16_units(bytes: &[u8]) -> Option<Vec<u16>> {
    let (little_endian, body) = match bytes {
        [0xFF, 0xFE, body @ ..] => (true, body),
        [0xFE, 0xFF, body @ ..] => (false, body),
        _ => return None,
    };
    Some(
        body.as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| {
                if little_endian {
                    u16::from_le_bytes(pair)
                } else {
                    u16::from_be_bytes(pair)
                }
            })
            .collect(),
    )
}

pub(crate) fn size_limit(path: &Path) -> u64 {
    if is_pdf(path) {
        MAX_PDF_BYTES
    } else if is_docx(path) {
        MAX_DOCX_BYTES
    } else {
        MAX_FILE_BYTES
    }
}

fn first_heading(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|t| t.trim().to_string())
}

fn hidden(entry: &DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();
    entry.depth() > 0
        && (name.starts_with('.')
            || (entry.file_type().is_some_and(|t| t.is_dir())
                && SKIP_DIRS.contains(&name.as_ref())))
}

pub fn load_dir(root: &Path, prefix: &str) -> Result<Loaded> {
    if !root.exists() {
        return Err(Error::NotFound(format!(
            "path {}; check the path, which is relative to the current folder, see {}#bad-input",
            root.display(),
            lumen_core::TROUBLESHOOTING
        )));
    }
    if root.is_file() {
        let (kind, language) = classify(root)
            .ok_or_else(|| Error::Invalid(format!("unsupported file {}", root.display())))?;
        let raw = read_text(root)?;
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Ok(vec![normalise(format!("{prefix}{name}"), kind, language, &raw)].into());
    }
    let uri = |path: &Path| {
        let rel = path.strip_prefix(root).unwrap_or(path);
        format!("{prefix}{}", rel.to_string_lossy().replace('\\', "/"))
    };
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let walk = WalkBuilder::new(root)
        .hidden(false)
        .ignore(false)
        .git_global(false)
        .sort_by_file_name(std::ffi::OsStr::cmp)
        .filter_entry(|e| !hidden(e))
        .build();
    for entry in walk {
        let entry = entry.map_err(|e| Error::Io(std::io::Error::other(e.to_string())))?;
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Some((kind, language)) = classify(entry.path()) else {
            continue;
        };
        let limit = size_limit(entry.path());
        if entry.metadata().map(|m| m.len()).unwrap_or(u64::MAX) > limit {
            skipped.push(format!(
                "{} (larger than {} MB)",
                uri(entry.path()),
                limit / (1024 * 1024)
            ));
            continue;
        }
        files.push((uri(entry.path()), entry.into_path(), kind, language));
    }
    let total = files.len();
    let docs = files.into_iter().map(|(uri, path, kind, language)| {
        read_text(&path)
            .map(|raw| normalise(uri.clone(), kind, language, &raw))
            .map_err(|e| format!("{uri} ({e})"))
    });
    Ok(Loaded {
        docs: Box::new(docs),
        total,
        skipped,
        validity: Validity::default(),
        dated: HashMap::new(),
    })
}

fn is_remote_git(url: &str) -> bool {
    ["https://", "ssh://", "git@"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
}

pub fn clone_repo(url: &str, rev: Option<&str>, dest: &Path) -> Result<()> {
    if !is_remote_git(url) {
        return Err(Error::Invalid(format!(
            "git source '{url}' must be an https://, ssh:// or git@ URL; to index a local repository, ingest its working folder"
        )));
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
    let out = Command::new("git")
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "protocol.file.allow=never",
        ])
        .args(args)
        .output()?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let reason: Vec<&str> = said
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    Err(Error::Upstream(format!(
        "git {} failed: {}",
        args[0],
        reason.join(" ")
    )))
}

fn repo_name(url: &str) -> &str {
    let trimmed = url.trim_end_matches('/').trim_end_matches(".git");
    trimmed.rsplit(['/', ':']).next().unwrap_or("repo")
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
        }
        IngestSource::Git { url, rev } => {
            let name = repo_name(url).to_string();
            let dest = scratch.join(format!("{CLONE_PREFIX}{name}-{}", lumen_core::now_ms()));
            std::fs::create_dir_all(scratch)?;
            let held = hold(&dest)?;
            let (url, rev, dest2) = (url.clone(), rev.clone(), dest.clone());
            let loaded = tokio::task::spawn_blocking(move || {
                clone_repo(&url, rev.as_deref(), &dest2)?;
                load_dir(&dest2, &format!("{name}/"))
            })
            .await
            .map_err(|e| Error::Io(std::io::Error::other(e)))?;
            match loaded {
                Ok(loaded) => Ok(Loaded {
                    docs: Box::new(ClonedRepo {
                        docs: loaded.docs,
                        dir: dest,
                        held,
                    }),
                    ..loaded
                }),
                Err(e) => {
                    remove_clone(&dest, held);
                    Err(e)
                }
            }
        }
        IngestSource::Urls(urls) => load_urls(urls, fetched).await,
    }
}

pub fn is_clone_of(clone: &Path, url: &str) -> bool {
    clone
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(CLONE_PREFIX)?.rsplit_once('-'))
        .is_some_and(|(name, _)| name == repo_name(url))
}

pub fn sweep_clones(scratch: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(scratch) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut left = Vec::new();
    for entry in entries {
        let entry = entry?;
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with(CLONE_PREFIX)
        {
            continue;
        }
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            let removed = match hold(&path)? {
                Some(held) => remove_clone(&path, Some(held)),
                None => false,
            };
            if !removed {
                left.push(path);
            }
        } else if path.extension().is_some_and(|e| e == "lock") {
            let clone = path.with_extension("");
            if !clone.is_dir()
                && let Some(held) = hold(&clone)?
            {
                remove_clone(&clone, Some(held));
            }
        }
    }
    Ok(left)
}

fn lock_of(clone: &Path) -> PathBuf {
    let mut path = OsString::from(clone);
    path.push(".lock");
    path.into()
}

fn hold(clone: &Path) -> io::Result<Option<File>> {
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_of(clone))?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

fn remove_clone(clone: &Path, held: Option<File>) -> bool {
    let removed = std::fs::remove_dir_all(clone).is_ok() || !clone.exists();
    drop(held);
    if removed {
        let _ = std::fs::remove_file(lock_of(clone));
    }
    removed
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

pub fn web_doc(url: String, content_type: &str, body: &[u8]) -> Result<SourceDoc> {
    let media = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let path = url.split(['?', '#']).next().unwrap_or_default().to_string();
    let path = Path::new(&path);
    let (kind, text) = if media == "application/pdf" || body.starts_with(b"%PDF-") {
        (DocKind::Text, pdf_text(body)?)
    } else if media.ends_with("wordprocessingml.document") || is_docx(path) {
        (DocKind::Markdown, docx_text(body)?)
    } else {
        let text = decode_text(body).ok_or_else(|| {
            let media = if media.is_empty() {
                "an unknown type"
            } else {
                media.as_str()
            };
            Error::Invalid(format!("the page is not text ({media})"))
        })?;
        let kind = match classify(path) {
            _ if media.contains("html") => DocKind::Html,
            Some((DocKind::Markdown, _)) => DocKind::Markdown,
            _ => DocKind::Text,
        };
        (kind, text)
    };
    Ok(normalise(url, kind, None, &text))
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
    let mut docs = Vec::new();
    let mut skipped = Vec::new();
    for (url, page) in pages {
        let read = match page {
            Ok((content_type, body)) => {
                let url = url.clone();
                tokio::task::spawn_blocking(move || web_doc(url, &content_type, &body))
                    .await
                    .map_err(|e| Error::Io(std::io::Error::other(e)))?
            }
            Err(e) => Err(e),
        };
        match read {
            Ok(doc) => docs.push(doc),
            Err(e) => skipped.push(format!("{url} ({e})")),
        }
    }
    if docs.is_empty() && !skipped.is_empty() {
        return Err(Error::Upstream(format!(
            "no page could be fetched: {}",
            skipped.join("; ")
        )));
    }
    Ok(Loaded {
        skipped,
        ..docs.into()
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn a_clone_left_by_a_crash_is_swept_and_a_held_one_stays() {
        let scratch = tempfile::tempdir().unwrap();
        let [left, busy] = ["git-left.js-1", "git-busy-2"].map(|name| {
            let dir = scratch.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("a.md"), "text").unwrap();
            dir
        });
        let held = hold(&busy).unwrap();
        let orphan = lock_of(&scratch.path().join("git-never-made-3"));
        std::fs::write(&orphan, "").unwrap();

        assert_eq!(
            sweep_clones(scratch.path()).unwrap(),
            std::slice::from_ref(&busy)
        );

        assert!(!left.exists() && !lock_of(&left).exists() && !orphan.exists());
        assert!(busy.join("a.md").exists());
        drop(held);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !sweep_clones(scratch.path()).unwrap().is_empty() {
            assert!(Instant::now() < deadline, "the released clone stays held");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!busy.exists());
    }

    fn read(root: &Path) -> (Vec<SourceDoc>, Vec<String>) {
        let loaded = load_dir(root, "").unwrap();
        let mut skipped = loaded.skipped;
        let mut docs = Vec::new();
        for doc in loaded.docs {
            match doc {
                Ok(doc) => docs.push(doc),
                Err(reason) => skipped.push(reason),
            }
        }
        (docs, skipped)
    }

    #[test]
    fn a_clone_belongs_to_the_repository_it_is_named_after() {
        let url = "https://github.com/rust-lang/log.git";
        assert!(is_clone_of(Path::new("scratch/git-log-17"), url));
        assert!(!is_clone_of(Path::new("scratch/git-log-rs-17"), url));
        assert!(!is_clone_of(Path::new("scratch/git-serde-17"), url));
    }

    #[test]
    fn a_repository_is_named_after_its_last_part() {
        for url in [
            "https://github.com/rust-lang/log.git",
            "https://github.com/rust-lang/log/",
            "git@github.com:rust-lang/log.git",
            "git@example.com:log.git",
        ] {
            assert_eq!(repo_name(url), "log", "{url}");
        }
    }

    #[test]
    fn a_failed_git_command_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let err = git(dir.path(), &["checkout", "nowhere"]).unwrap_err();
        let said = err.to_string();
        assert!(said.contains("git checkout failed: "), "{said}");
        assert!(said.contains("not a git repository"), "{said}");
    }

    #[test]
    fn git_sources_must_be_remote_urls() {
        assert!(is_remote_git("https://github.com/rust-lang/log.git"));
        assert!(is_remote_git("ssh://git@example.com/team/repo.git"));
        assert!(is_remote_git("git@github.com:rust-lang/log.git"));
        assert!(!is_remote_git("file:///srv/repo.git"));
        assert!(!is_remote_git("C:/work/repo.git"));
        let dest = tempfile::tempdir().unwrap();
        let err = clone_repo("C:/work/repo.git", None, dest.path()).unwrap_err();
        assert!(err.to_string().contains("ingest its working folder"));
    }

    #[test]
    fn fetched_files_are_read_by_their_type_not_as_raw_bytes() {
        let read = |url: &str, media: &str, body: &[u8]| web_doc(url.into(), media, body);
        let pdf = crate::pdf::sample(&["Quokkas smile."]);
        for (url, media) in [
            ("https://a.example/paper", "application/pdf"),
            (
                "https://a.example/paper.pdf?v=2",
                "application/octet-stream",
            ),
        ] {
            let doc = read(url, media, &pdf).unwrap();
            assert_eq!(doc.text.trim(), "Quokkas smile.");
        }
        let docx = crate::docx::sample(
            "<w:document><w:body><w:p><w:r><w:t>Numbats.</w:t></w:r></w:p></w:body></w:document>",
            None,
        );
        let doc = read("https://a.example/n.docx", "", &docx).unwrap();
        assert_eq!(doc.text, "Numbats.");
        let error = read(
            "https://a.example/logo",
            "image/png",
            b"\x89PNG\r\n\x1a\n\0\0",
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("not text (image/png)"), "{error}");
        let doc = read("https://a.example/t", "text/plain", b"caf\xe9").unwrap();
        assert_eq!(doc.text, "caf\u{e9}");
        let doc = read("https://a.example/g.md?raw=1", "text/plain", b"# Guide").unwrap();
        assert_eq!((doc.kind, doc.title.as_str()), (DocKind::Markdown, "Guide"));
    }

    #[test]
    fn decodes_bom_utf16_and_windows_1252_text() {
        let decode = |bytes: &[u8]| decode_text(bytes).unwrap();
        assert_eq!(decode("\u{feff}Café’s".as_bytes()), "Café’s");
        assert_eq!(decode(b"Let\x92s go \x96 caf\xe9"), "Let’s go – café");
        assert_eq!(decode_text(b"PK\x03\x04\x00\x00"), None);
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("Hi’".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode(&utf16), "Hi’");
    }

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
        std::fs::write(dir.path().join("huge.txt"), vec![b'a'; 2 * 1024 * 1024]).unwrap();
        let (docs, skipped) = read(dir.path());
        assert_eq!(skipped, ["huge.txt (larger than 1 MB)"]);
        let uris: Vec<&str> = docs.iter().map(|d| d.uri.as_str()).collect();
        assert_eq!(uris, ["guide/intro.md", "lib.rs"]);
        assert_eq!(docs[0].title, "Intro");
        assert_eq!(docs[0].text, "# Intro\n\nHello");
        assert_eq!(docs[1].language.as_deref(), Some("rust"));
    }

    #[test]
    fn folders_in_a_repository_leave_out_what_git_ignores() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            ".git/info/exclude",
            "private.md
",
        );
        write(
            ".gitignore",
            "/data/corpora
*.log.txt
",
        );
        write(
            "docs/.gitignore",
            "draft.md
",
        );
        write("data/corpora/book/chapter.md", "# Chapter");
        write("data/golden.md", "# Golden");
        write("docs/draft.md", "# Draft");
        write("docs/guide.md", "# Guide");
        write("private.md", "# Private");
        write("run.log.txt", "log");
        let uris =
            |root: &Path| -> Vec<String> { read(root).0.into_iter().map(|d| d.uri).collect() };
        assert_eq!(uris(dir.path()), ["data/golden.md", "docs/guide.md"]);
        assert_eq!(uris(&dir.path().join("data/corpora")), ["book/chapter.md"]);
        assert_eq!(uris(&dir.path().join("docs")), ["guide.md"]);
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
        assert_eq!(
            uploaded("notes.txt", b"caf\xe9").unwrap().unwrap().text,
            "café"
        );
        assert!(uploaded("notes.txt", &[0x7f, 0x00, 0x01]).is_err());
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
        let (docs, skipped) = read(dir.path());
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].starts_with("scan.pdf ("), "{skipped:?}");
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].uri, "guide.pdf");
        assert!(docs[0].text.contains("Borrowing rules"));
    }

    #[test]
    fn word_documents_become_markdown_in_uploads_and_folders() {
        let docx = crate::docx::sample(
            r#"<w:document><w:body><w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Guide</w:t></w:r></w:p><w:p><w:r><w:t>Borrowing rules</w:t></w:r></w:p></w:body></w:document>"#,
            None,
        );
        let doc = uploaded("notes/Guide.DOCX", &docx).unwrap().unwrap();
        assert_eq!(doc.uri, "upload/notes/Guide.DOCX");
        assert_eq!(doc.title, "Guide");
        assert_eq!(doc.text, "# Guide\n\nBorrowing rules");
        assert!(uploaded("broken.docx", b"PK nope").is_err());

        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("guide.docx"), &docx).unwrap();
        std::fs::write(dir.path().join("broken.docx"), b"not a zip").unwrap();
        let (docs, skipped) = read(dir.path());
        assert!(skipped[0].starts_with("broken.docx ("), "{skipped:?}");
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].uri, "guide.docx");
    }

    #[tokio::test]
    async fn names_every_page_that_could_not_be_fetched() {
        let urls = vec![
            "http://127.0.0.1:9/a".to_string(),
            "http://127.0.0.1:9/a#x".into(),
        ];
        let Err(err) = load_urls(&urls, &|_, _| {}).await else {
            panic!("expected an error");
        };
        let err = err.to_string();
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
