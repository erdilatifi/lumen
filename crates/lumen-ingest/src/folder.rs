use std::collections::HashSet;
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use ignore::{DirEntry, WalkBuilder};
use lumen_core::bytes_hash;
use lumen_core::types::{DocKind, SourceDoc};

use crate::docx::{is_docx, read_docx};
use crate::load::{SKIP_DIRS, classify, decode_text, normalise, size_limit};
use crate::pdf::{PdfProblem, is_pdf, read_pdf};

pub const UNKNOWN_FORMAT: &str = "Lumen cannot read this kind of file.";
pub const EMPTY: &str = "The file is empty.";
pub const LOCKED: &str = "The file is locked with a password.";
pub const SCANNED: &str =
    "The PDF has no text. It is probably a scan, which is only a picture of each page.";
pub const NO_ACCESS: &str = "Lumen is not allowed to open this.";
pub const SECRET: &str = "It may hold passwords or keys.";
pub const LINK: &str = "It is a link to a place outside this folder.";
pub const OTHER_DRIVE: &str = "It is another drive. Connect it as its own folder to read it.";
pub const SYSTEM: &str = "It belongs to the system of this computer.";
pub const BROWSER: &str = "It is a browser profile, which holds passwords and history.";
pub const HIDDEN: &str = "It is hidden.";
pub const BUILT: &str = "It is a folder of built or downloaded files.";
pub const GIT_IGNORED: &str = "A .gitignore file in the folder leaves it out.";
const OCR_FAILED: &str =
    "The PDF is a scan, and the text recognition on this computer did not work for it.";
const NO_TEXT: &str = "The file has no text.";
const DAMAGED: &str = "The file is damaged, or it is not the kind of file its name says.";
const GONE: &str = "The file was moved or deleted while Lumen was reading.";
const UNREADABLE: &str = "The computer could not read this.";

const PASSWORD_WORDS: &[&str] = &[
    "credential",
    "credentials",
    "kennwort",
    "kennwörter",
    "logins",
    "passwd",
    "password",
    "passwords",
    "passwort",
    "passwörter",
    "secret",
    "secrets",
];
const PASSWORD_LISTS: &[&str] = &["passwords", "passwörter", "kennwörter"];
const KEY_NAMES: &[&str] = &["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"];
const KEY_ENDINGS: &[&str] = &[
    "gpg", "jks", "kdb", "kdbx", "keystore", "p12", "pem", "pfx", "ppk",
];
const SECRET_FILES: &[&str] = &[
    ".env",
    ".envrc",
    ".git-credentials",
    ".htpasswd",
    ".netrc",
    ".npmrc",
    ".pgpass",
    ".pypirc",
];
const SECRET_FOLDERS: &[&str] = &[".aws", ".gnupg", ".kube", ".password-store", ".ssh"];
const BROWSER_FILES: &[&str] = &["Login Data", "Local State", "cookies.sqlite", "key4.db"];
const SYSTEM_FOLDERS: &[&str] = &[
    "/Applications",
    "/Library",
    "/System",
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/lib",
    "/lib32",
    "/lib64",
    "/private/etc",
    "/proc",
    "/sbin",
    "/sys",
    "/usr",
];
const DRIVE_SYSTEM_FOLDERS: &[&str] = &[
    "$recycle.bin",
    "program files",
    "program files (x86)",
    "programdata",
    "system volume information",
    "windows",
];

#[derive(Debug, Clone)]
pub struct FoundFile {
    pub path: String,
    pub file: PathBuf,
    pub size: u64,
    pub modified_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct FolderScan {
    pub files: Vec<FoundFile>,
    pub left_out: Vec<LeftOut>,
    pub unreadable_folders: Vec<LeftOut>,
}

impl FolderScan {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.left_out.is_empty() && self.unreadable_folders.is_empty()
    }
}

#[derive(Debug)]
pub struct ReadFile {
    pub doc: SourceDoc,
    pub hash: String,
    pub missing: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    Skipped(String),
    Failed(String),
}

fn failed(reason: &str) -> Unread {
    Unread::Failed(reason.into())
}

fn skipped(reason: &str) -> Unread {
    Unread::Skipped(reason.into())
}

pub fn is_system_folder(folder: &Path) -> bool {
    let named = |names: &[&str]| {
        folder
            .file_name()
            .is_some_and(|n| names.contains(&n.to_string_lossy().to_lowercase().as_str()))
    };
    let on_a_drive = folder.parent().is_some_and(|p| p.parent().is_none());
    SYSTEM_FOLDERS.iter().any(|s| folder == Path::new(s))
        || (on_a_drive && named(DRIVE_SYSTEM_FOLDERS))
        || named(&["appdata"])
        || (named(&["library"]) && folder.join("Keychains").is_dir())
}

fn is_secret_folder(name: &std::ffi::OsStr) -> bool {
    SECRET_FOLDERS.contains(&name.to_string_lossy().to_lowercase().as_str())
}

fn is_browser_profile(folder: &Path) -> bool {
    BROWSER_FILES.iter().any(|f| folder.join(f).is_file())
}

pub fn refusal(folder: &Path) -> Option<&'static str> {
    if folder.ancestors().any(is_browser_profile) {
        return Some(BROWSER);
    }
    if folder == Path::new("/") || folder.ancestors().any(is_system_folder) {
        return Some(SYSTEM);
    }
    folder.iter().any(is_secret_folder).then_some(SECRET)
}

fn is_secret(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let (stem, ending) = name.rsplit_once('.').unwrap_or((&name, ""));
    let written_code = matches!(classify(path), Some((DocKind::Code, Some(l))) if l != "config");
    SECRET_FILES.contains(&name.as_str())
        || name.starts_with(".env.")
        || ending == "env"
        || KEY_ENDINGS.contains(&ending)
        || KEY_NAMES.contains(&stem)
        || KEY_NAMES.contains(&name.as_str())
        || (!written_code
            && (PASSWORD_WORDS.contains(&stem)
                || stem
                    .rsplit([' ', '-', '_', '.'])
                    .next()
                    .is_some_and(|word| PASSWORD_LISTS.contains(&word))))
}

fn too_large(limit: u64) -> String {
    format!(
        "It is larger than {} MB, the limit for this kind of file.",
        limit / (1024 * 1024)
    )
}

fn io_reason(e: &std::io::Error) -> &'static str {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => NO_ACCESS,
        std::io::ErrorKind::NotFound => GONE,
        _ => UNREADABLE,
    }
}

fn failed_at(error: &ignore::Error) -> Option<&Path> {
    match error {
        ignore::Error::WithPath { path, .. } => Some(path),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            failed_at(err)
        }
        _ => None,
    }
}

fn folder_refusal(entry: &DirEntry) -> Option<&'static str> {
    if is_system_folder(entry.path()) {
        Some(SYSTEM)
    } else if is_browser_profile(entry.path()) {
        Some(BROWSER)
    } else {
        is_secret_folder(entry.file_name()).then_some(SECRET)
    }
}

#[cfg(unix)]
pub fn drive_of(folder: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(folder).ok().map(|m| m.dev())
}

#[cfg(not(unix))]
pub fn drive_of(_: &Path) -> Option<u64> {
    None
}

type NotEntered = std::sync::Arc<std::sync::Mutex<Vec<(PathBuf, &'static str)>>>;

fn walk(root: &Path, heeds_gitignore: bool) -> (ignore::Walk, NotEntered) {
    let not_entered = NotEntered::default();
    let seen = not_entered.clone();
    let drive = drive_of(root);
    let walk = WalkBuilder::new(root)
        .hidden(false)
        .ignore(false)
        .git_ignore(heeds_gitignore)
        .git_exclude(heeds_gitignore)
        .git_global(false)
        .parents(false)
        .follow_links(false)
        .sort_by_file_name(std::ffi::OsStr::cmp)
        .filter_entry(move |entry| {
            if entry.depth() == 0 || !entry.file_type().is_some_and(|t| t.is_dir()) {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            let elsewhere = drive_of(entry.path()).is_some_and(|d| Some(d) != drive);
            let reason = folder_refusal(entry)
                .or_else(|| name.starts_with('.').then_some(HIDDEN))
                .or_else(|| SKIP_DIRS.contains(&name.as_ref()).then_some(BUILT))
                .or_else(|| elsewhere.then_some(OTHER_DRIVE));
            let Some(reason) = reason else {
                return true;
            };
            let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
            seen.push((entry.path().to_path_buf(), reason));
            false
        })
        .build();
    (walk, not_entered)
}

fn taken(not_entered: &NotEntered) -> Vec<(PathBuf, &'static str)> {
    std::mem::take(&mut *not_entered.lock().unwrap_or_else(|e| e.into_inner()))
}

fn relative_to(root: &Path, path: &Path) -> String {
    let path = path.strip_prefix(root).unwrap_or(path);
    path.to_string_lossy().replace('\\', "/")
}

pub fn scan_folder(root: &Path) -> std::io::Result<FolderScan> {
    scan(&root.canonicalize()?, None)
}

pub fn survey_folder(root: &Path) -> std::io::Result<(FolderScan, Vec<LeftOut>)> {
    let root = root.canonicalize()?;
    let mut met = HashSet::new();
    let scan = scan(&root, Some(&mut met))?;
    Ok((scan, passed_over(&root, &met)))
}

fn passed_over(root: &Path, met: &HashSet<PathBuf>) -> Vec<LeftOut> {
    let (every, not_entered) = walk(root, false);
    let mut passed: Vec<(PathBuf, &str)> = every
        .flatten()
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .map(DirEntry::into_path)
        .filter_map(|path| {
            let hidden = path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
            let reason = match (is_secret(&path), met.contains(&path)) {
                (true, false) => SECRET,
                (false, false) => GIT_IGNORED,
                (false, true) if hidden => HIDDEN,
                _ => return None,
            };
            Some((path, reason))
        })
        .collect();
    let folders = taken(&not_entered);
    passed.extend(
        folders
            .into_iter()
            .filter(|(path, r)| [HIDDEN, BUILT].contains(r) || !met.contains(path)),
    );
    passed
        .into_iter()
        .map(|(path, reason)| LeftOut {
            path: relative_to(root, &path),
            reason: reason.into(),
        })
        .collect()
}

fn scan(root: &Path, mut met: Option<&mut HashSet<PathBuf>>) -> std::io::Result<FolderScan> {
    std::fs::read_dir(root)?;
    let relative = |path: &Path| relative_to(root, path);
    let (walk, refused) = walk(root, true);
    let mut scan = FolderScan::default();
    for entry in walk {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                if let Some(folder) = failed_at(&e).filter(|p| *p != root) {
                    let reason = e.io_error().map_or(UNREADABLE, io_reason);
                    scan.unreadable_folders.push(LeftOut {
                        path: relative(folder),
                        reason: reason.into(),
                    });
                    continue;
                }
                return Err(e
                    .into_io_error()
                    .unwrap_or_else(|| std::io::Error::other(UNREADABLE)));
            }
        };
        let path = relative(entry.path());
        let Some(kind) = entry.file_type() else {
            continue;
        };
        if let Some(met) = met.as_deref_mut().filter(|_| kind.is_file()) {
            met.insert(entry.path().to_path_buf());
        }
        let reason = if kind.is_symlink() {
            match entry.path().canonicalize() {
                Ok(target) if target.starts_with(&root) => continue,
                _ => LINK.into(),
            }
        } else if !kind.is_file() {
            continue;
        } else if is_secret(entry.path()) {
            SECRET.into()
        } else if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        } else if classify(entry.path()).is_none() {
            UNKNOWN_FORMAT.into()
        } else {
            let limit = size_limit(entry.path());
            match entry.metadata() {
                Ok(m) if m.len() == 0 => EMPTY.into(),
                Ok(m) if m.len() > limit => too_large(limit),
                Ok(m) => {
                    scan.files.push(FoundFile {
                        path,
                        file: entry.into_path(),
                        size: m.len(),
                        modified_at: m
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_millis() as i64),
                    });
                    continue;
                }
                Err(_) => UNREADABLE.into(),
            }
        };
        scan.left_out.push(LeftOut { path, reason });
    }
    for (path, reason) in &taken(&refused) {
        if let Some(met) = met.as_deref_mut() {
            met.insert(path.clone());
        }
        if [HIDDEN, BUILT].contains(reason) {
            continue;
        }
        let left = LeftOut {
            path: relative(path),
            reason: (*reason).into(),
        };
        if *reason == OTHER_DRIVE {
            scan.unreadable_folders.push(left);
        } else {
            scan.left_out.push(left);
        }
    }
    Ok(scan)
}

fn bytes_of(root: &Path, file: &Path) -> std::result::Result<Vec<u8>, Unread> {
    let refused = |e: std::io::Error| failed(io_reason(&e));
    let inside = root.canonicalize().map_err(refused)?;
    let target = file.canonicalize().map_err(refused)?;
    if !target.starts_with(&inside) {
        return Err(skipped(LINK));
    }
    let limit = size_limit(file);
    let mut bytes = Vec::new();
    std::fs::File::open(target)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut bytes))
        .map_err(refused)?;
    if bytes.len() as u64 > limit {
        return Err(Unread::Skipped(too_large(limit)));
    }
    Ok(bytes)
}

pub fn hash_file(root: &Path, file: &Path) -> Option<String> {
    bytes_of(root, file).ok().map(|b| bytes_hash(&b))
}

pub fn read_file(root: &Path, file: &Path, uri: String) -> std::result::Result<ReadFile, Unread> {
    catch_unwind(AssertUnwindSafe(|| read(root, file, uri))).unwrap_or(Err(failed(DAMAGED)))
}

fn read(root: &Path, file: &Path, uri: String) -> std::result::Result<ReadFile, Unread> {
    let (kind, language) = classify(file).ok_or_else(|| skipped(UNKNOWN_FORMAT))?;
    let bytes = bytes_of(root, file)?;
    let mut missing = None;
    let raw = if bytes.is_empty() {
        return Err(skipped(EMPTY));
    } else if is_pdf(file) {
        let pdf = read_pdf(&bytes).map_err(|problem| match problem {
            PdfProblem::Locked => failed(LOCKED),
            PdfProblem::NoText => failed(SCANNED),
            PdfProblem::Ocr(_) => failed(OCR_FAILED),
            PdfProblem::Other(_) => failed(DAMAGED),
        })?;
        missing = (pdf.picture_pages > 0).then(|| {
            format!(
                "{} of {} pages have no text, only pictures. The other pages were read.",
                pdf.picture_pages, pdf.pages
            )
        });
        pdf.text
    } else if is_docx(file) {
        if is_locked_office(&bytes) {
            return Err(failed(LOCKED));
        }
        read_docx(&bytes).map_err(|_| failed(DAMAGED))?
    } else {
        decode_text(&bytes).ok_or_else(|| failed(DAMAGED))?
    };
    if is_private_key(&raw) {
        return Err(skipped(SECRET));
    }
    let doc = normalise(uri, kind, language, &raw);
    if doc.text.trim().is_empty() {
        return Err(skipped(NO_TEXT));
    }
    Ok(ReadFile {
        hash: bytes_hash(&bytes),
        doc,
        missing,
    })
}

fn is_locked_office(bytes: &[u8]) -> bool {
    let wanted: Vec<u8> = "EncryptedPackage"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) && bytes.windows(wanted.len()).any(|w| w == wanted)
}

fn is_private_key(text: &str) -> bool {
    let first = text.trim_start().lines().next().unwrap_or_default();
    first.starts_with("-----BEGIN") && first.contains("PRIVATE KEY")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCKED_WORD: &[u8] =
        b"\xD0\xCF\x11\xE0....E\0n\0c\0r\0y\0p\0t\0e\0d\0P\0a\0c\0k\0a\0g\0e\0";

    struct Place(tempfile::TempDir);

    impl Place {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }

        fn root(&self) -> PathBuf {
            self.0.path().join("notes")
        }

        fn write(&self, path: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
            let file = self.0.path().join("notes").join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, bytes).unwrap();
            file
        }

        fn scan(&self) -> FolderScan {
            scan_folder(&self.root()).unwrap()
        }

        fn found(&self) -> Vec<String> {
            self.scan().files.into_iter().map(|f| f.path).collect()
        }

        fn left_out(&self) -> Vec<(String, String)> {
            let mut left: Vec<_> = self
                .scan()
                .left_out
                .into_iter()
                .map(|l| (l.path, l.reason))
                .collect();
            left.sort();
            left
        }

        fn passed_over(&self) -> Vec<(String, String)> {
            let mut passed: Vec<_> = survey_folder(&self.root())
                .unwrap()
                .1
                .into_iter()
                .map(|l| (l.path, l.reason))
                .collect();
            passed.sort();
            passed
        }

        fn read(&self, path: &str) -> std::result::Result<ReadFile, Unread> {
            read_file(
                &self.root(),
                &self.root().join(path),
                format!("notes/{path}"),
            )
        }
    }

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(a, b)| ((*a).into(), (*b).into()))
            .collect()
    }

    #[test]
    fn files_that_cannot_be_read_say_why() {
        let place = Place::new();
        let pdf = crate::pdf::sample_pages(&[Some("Borrowing rules")]);
        place.write("scan.pdf", crate::pdf::sample_pages(&[None, None]));
        place.write("locked.pdf", crate::pdf::locked(&pdf));
        place.write("locked.docx", LOCKED_WORD);
        place.write("broken.pdf", "%PDF-1.4 nope");
        place.write("broken.docx", "nope");
        place.write("bytes.txt", [1, 0, 2]);
        place.write("blank.md", " \n\n");
        place.write("key.txt", "-----BEGIN OPENSSH PRIVATE KEY-----\nabc");
        for (path, reason) in [
            ("scan.pdf", failed(SCANNED)),
            ("locked.pdf", failed(LOCKED)),
            ("locked.docx", failed(LOCKED)),
            ("broken.pdf", failed(DAMAGED)),
            ("broken.docx", failed(DAMAGED)),
            ("bytes.txt", failed(DAMAGED)),
            ("blank.md", skipped(NO_TEXT)),
            ("key.txt", skipped(SECRET)),
            ("gone.md", failed(GONE)),
        ] {
            assert_eq!(place.read(path).unwrap_err(), reason, "{path}");
        }
    }

    #[test]
    fn a_pdf_with_some_scanned_pages_is_partly_read() {
        let place = Place::new();
        let pages = [Some("Borrowing rules"), None, Some("Moves"), None];
        place.write("mixed.pdf", crate::pdf::sample_pages(&pages));
        place.write("whole.pdf", crate::pdf::sample_pages(&pages[..1]));
        let mixed = place.read("mixed.pdf").unwrap();
        assert!(mixed.doc.text.contains("Borrowing rules"));
        assert_eq!(
            mixed.missing.as_deref(),
            Some("2 of 4 pages have no text, only pictures. The other pages were read.")
        );
        assert_eq!(place.read("whole.pdf").unwrap().missing, None);
    }

    #[test]
    fn unknown_empty_and_large_files_are_left_out_with_a_reason() {
        let place = Place::new();
        place.write("guide.md", "# Guide");
        place.write("photo.heic", "x");
        place.write("Makefile", "x");
        place.write("empty.txt", "");
        place.write("large.txt", vec![b'a'; 1024 * 1024 + 1]);
        place.write(".DS_Store", "x");
        place.write("node_modules/a/readme.md", "x");
        assert_eq!(place.found(), ["guide.md"]);
        assert_eq!(
            place.left_out(),
            pairs(&[
                ("Makefile", UNKNOWN_FORMAT),
                ("empty.txt", EMPTY),
                (
                    "large.txt",
                    "It is larger than 1 MB, the limit for this kind of file."
                ),
                ("photo.heic", UNKNOWN_FORMAT),
            ])
        );
    }

    #[test]
    fn passwords_keys_and_profiles_are_left_out() {
        let place = Place::new();
        let secret = [
            ".env",
            ".env.local",
            "app/prod.env",
            "id_ed25519",
            "server.pem",
            "vault.kdbx",
            "passwords.txt",
            "Chrome Passwords.md",
            "secrets.yaml",
            ".netrc",
        ];
        let open = [
            "how-to-reset-a-password.md",
            "password-policy.md",
            "src/password.rs",
            "src/secrets.py",
        ];
        for path in secret.iter().chain(&open) {
            place.write(path, "text");
        }
        place.write(".ssh/config.txt", "x");
        place.write("old/.AWS/notes.md", "x");
        place.write("Profile/Login Data", "x");
        place.write("Profile/notes.md", "x");
        assert_eq!(place.found(), open);
        let mut wanted = pairs(&secret.map(|path| (path, SECRET)));
        wanted.extend(pairs(&[
            (".ssh", SECRET),
            ("old/.AWS", SECRET),
            ("Profile", BROWSER),
        ]));
        wanted.sort();
        assert_eq!(place.left_out(), wanted);
    }

    #[test]
    fn system_folders_and_profiles_cannot_be_added() {
        for folder in [
            "/",
            "/etc",
            "/usr/share/doc",
            "/home/me/.ssh/keys",
            "/home/me/.SSH",
        ] {
            assert!(refusal(Path::new(folder)).is_some(), "{folder}");
        }
        assert_eq!(refusal(Path::new("/home/me/etc/usr")), None);
        let place = Place::new();
        place.write("AppData/Browser/Login Data", "x");
        place.write("AppData/Editor/state.json", "x");
        let programs = place.root().join("AppData");
        assert_eq!(refusal(&programs.join("Browser/Default")), Some(BROWSER));
        assert_eq!(refusal(&programs.join("Editor")), Some(SYSTEM));
    }

    #[cfg(unix)]
    #[test]
    fn links_that_lead_outside_are_never_followed() {
        use std::os::unix::fs::symlink;
        let place = Place::new();
        place.write("guide.md", "# Guide");
        place.write("../outside/private.md", "# Private");
        let outside = place.0.path().join("outside");
        symlink(&outside, place.root().join("folder")).unwrap();
        symlink(outside.join("private.md"), place.root().join("file.md")).unwrap();
        symlink(place.root().join("guide.md"), place.root().join("same.md")).unwrap();
        assert_eq!(place.found(), ["guide.md"]);
        assert_eq!(
            place.left_out(),
            pairs(&[("file.md", LINK), ("folder", LINK)])
        );
        assert_eq!(place.read("file.md").unwrap_err(), skipped(LINK));
        assert_eq!(place.read("folder/private.md").unwrap_err(), skipped(LINK));
        let file = place.root().join("file.md");
        assert_eq!(hash_file(&place.root(), &file), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_drive_inside_the_folder_is_named_and_not_read() {
        let scan = scan_folder(Path::new("/dev")).unwrap();
        let named = |left: &LeftOut| left.path == "shm" && left.reason == OTHER_DRIVE;
        assert!(scan.unreadable_folders.iter().any(named));
        assert!(scan.files.iter().all(|f| !f.path.starts_with("shm/")));
    }

    #[cfg(windows)]
    #[test]
    fn a_volume_mounted_at_a_folder_is_left_out_as_a_link() {
        if std::env::var_os("CI").is_none() {
            return;
        }
        let run = |program: &str, args: &[&str]| {
            let done = std::process::Command::new(program).args(args).output();
            let done = done.unwrap();
            assert!(done.status.success(), "{program} {args:?}");
            String::from_utf8_lossy(&done.stdout).trim().to_owned()
        };
        let place = Place::new();
        place.write("guide.md", "# Guide");
        let mounted = place.root().join("volume");
        let drive = std::env::var("SystemDrive").unwrap();
        let volume = run("mountvol", &[&format!("{drive}\\"), "/L"]);
        assert!(volume.starts_with(r"\\?\Volume{"), "{volume}");
        let at = mounted.to_str().unwrap();
        run("cmd", &["/C", "mklink", "/J", at, &volume]);
        assert!(mounted.join("Windows").is_dir());
        let (found, left_out) = (place.found(), place.left_out());
        std::fs::remove_dir(&mounted).unwrap();
        assert_eq!(found, ["guide.md"]);
        assert_eq!(left_out, pairs(&[("volume", LINK)]));
    }

    #[test]
    fn rules_of_a_repository_around_the_folder_do_not_empty_it() {
        let place = Place::new();
        place.write("../.git/HEAD", "x");
        place.write("../.gitignore", "*");
        place.write("guide.md", "# Guide");
        assert_eq!(place.found(), ["guide.md"]);
    }

    #[test]
    fn a_folder_that_is_gone_is_an_error() {
        let place = Place::new();
        assert!(scan_folder(&place.root()).is_err());
        let file = place.write("guide.md", "# Guide");
        assert!(scan_folder(&file).is_err());
    }

    #[test]
    fn what_is_passed_over_without_a_word_can_be_counted() {
        let place = Place::new();
        place.write("kept.md", "text");
        place.write(".notes.md", "text");
        place.write(".env", "KEY=1");
        place.write(".git/config", "text");
        place.write("node_modules/dep/index.js", "text");
        place.write(".gitignore", "drafts/\nscratch.md\n");
        place.write("drafts/plan.md", "text");
        place.write("scratch.md", "text");
        let row = |path: &str, reason: &str| (path.to_owned(), reason.to_owned());
        assert_eq!(
            place.passed_over(),
            [
                row(".git", HIDDEN),
                row(".gitignore", HIDDEN),
                row(".notes.md", HIDDEN),
                row("drafts/plan.md", GIT_IGNORED),
                row("node_modules", BUILT),
                row("scratch.md", GIT_IGNORED),
            ]
        );
        assert_eq!(place.found(), ["kept.md"]);
    }

    #[test]
    fn a_secret_that_gitignore_names_is_counted_once() {
        let place = Place::new();
        place.write(".git/config", "text");
        place.write(".gitignore", ".env\n.ssh/\n");
        place.write(".env", "KEY=1");
        place.write(".ssh/config", "x");
        place.write("prod.env", "KEY=1");
        let mut counted = place.left_out();
        counted.extend(place.passed_over());
        counted.retain(|(_, reason)| reason == SECRET);
        counted.sort();
        assert_eq!(
            counted,
            pairs(&[(".env", SECRET), (".ssh", SECRET), ("prod.env", SECRET)])
        );
    }
}
