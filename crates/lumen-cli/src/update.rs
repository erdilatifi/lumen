use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail, ensure};
use clap::{ArgGroup, Args, ValueEnum};
use lumen_models::sha256_file;
use reqwest::{Client, StatusCode, header};
use ring::signature::{ED25519, UnparsedPublicKey};
use semver::Version;
use serde::{Deserialize, Serialize};

const KEY: Option<&str> = option_env!("LUMEN_UPDATE_KEY");
const URL: Option<&str> = option_env!("LUMEN_UPDATE_URL");
const RELEASES: &str = "https://github.com/erdilatifi/lumen/releases";
const MANIFEST: &str = "latest.json";
const MANIFEST_LIMIT: usize = 1 << 20;
const REMIND_AFTER: u64 = 24 * 60 * 60;
const STAGING: &str = ".update-staging";
const PREVIOUS: &str = ".update-previous";
const COMPLETE: &str = ".complete";
const SENDS: &str = "A check sends the version, the system and the channel, and nothing about you.";

#[derive(Args)]
#[command(group(ArgGroup::new("action").args(["check", "download", "apply", "skip", "later"])))]
pub struct UpdateArgs {
    #[arg(long, help = "Say whether a newer version exists (the default)")]
    check: bool,
    #[arg(
        long,
        help = "Download and verify the new version without installing it"
    )]
    download: bool,
    #[arg(long, help = "Download, verify and install the new version")]
    apply: bool,
    #[arg(long, value_name = "VERSION", help = "Do not offer this version again")]
    skip: Option<Version>,
    #[arg(long, help = "Do not offer an update for a day")]
    later: bool,
    #[arg(
        long,
        value_name = "LATEST_JSON",
        help = "Update from a latest.json on this computer, with its .sig and the file next to it"
    )]
    file: Option<PathBuf>,
    #[arg(long, help = "Follow this channel from now on")]
    channel: Option<Channel>,
    #[arg(
        long,
        default_value = "archive",
        hide = true,
        help = "The package to fetch, chosen by the desktop app"
    )]
    kind: Kind,
    #[arg(long, help = "Print JSON")]
    json: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Channel {
    #[default]
    Stable,
    Preview,
}

impl Channel {
    fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Preview => "preview",
        }
    }

    fn address(self) -> String {
        match (URL.filter(|url| !url.is_empty()), self) {
            (Some(url), _) => url.to_string(),
            (None, Self::Stable) => format!("{RELEASES}/latest/download/{MANIFEST}"),
            (None, Self::Preview) => format!("{RELEASES}/download/preview/{MANIFEST}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Archive,
    Nsis,
    Appimage,
    Deb,
}

#[derive(Deserialize)]
struct Manifest {
    version: Version,
    channel: Channel,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    security: bool,
    minimum_version: Option<Version>,
    files: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    platform: String,
    kind: Kind,
    name: String,
    url: String,
    sha256: String,
    size: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct Choices {
    #[serde(default)]
    channel: Channel,
    skipped: Option<Version>,
    later_until: Option<u64>,
}

impl Choices {
    fn path(data: &Path) -> PathBuf {
        data.join("update.json")
    }

    fn load(data: &Path) -> Self {
        fs::read(Self::path(data))
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    fn save(&self, data: &Path) -> Result<()> {
        fs::create_dir_all(data)?;
        let new = data.join("update.json.new");
        remove_file(&new)?;
        fs::write(&new, serde_json::to_vec(self)?)?;
        fs::rename(new, Self::path(data))?;
        Ok(())
    }

    fn postpones(&self, version: &Version, now: u64) -> bool {
        self.skipped.as_ref() == Some(version) || self.later_until.is_some_and(|until| now < until)
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Report {
    Off,
    Current {
        version: Version,
    },
    Available {
        version: Version,
        notes: String,
        security: bool,
        postponed: bool,
    },
    Ready {
        version: Version,
        path: PathBuf,
        sha256: String,
    },
    Installed {
        version: Version,
    },
}

struct Package {
    version: Version,
    path: PathBuf,
    sha256: String,
}

enum Source {
    Web(String),
    File(PathBuf),
}

struct Updater {
    data: PathBuf,
    key: Vec<u8>,
    current: Version,
    platform: String,
    channel: Channel,
    source: Source,
}

impl Updater {
    async fn newer(&self) -> Result<Option<Manifest>> {
        let (text, signature) = match &self.source {
            Source::Web(url) => (
                self.small(url).await?,
                self.small(&format!("{url}.sig")).await?,
            ),
            Source::File(path) => (read_small(path)?, read_small(&signature_of(path))?),
        };
        UnparsedPublicKey::new(&ED25519, &self.key)
            .verify(&text, &signature)
            .ok()
            .context("the update description has a wrong signature; nothing was changed")?;
        let manifest: Manifest =
            serde_json::from_slice(&text).context("the update description cannot be read")?;
        ensure!(
            manifest.channel == self.channel,
            "the update is for the {} channel and this copy follows {}",
            manifest.channel.name(),
            self.channel.name()
        );
        if manifest.version <= self.current {
            return Ok(None);
        }
        if let Some(minimum) = &manifest.minimum_version {
            ensure!(
                self.current >= *minimum,
                "Lumen {} cannot update to {} directly; install {minimum} first",
                self.current,
                manifest.version
            );
        }
        Ok(Some(manifest))
    }

    async fn check(&self) -> Result<Report> {
        Ok(match self.newer().await? {
            None => Report::Current {
                version: self.current.clone(),
            },
            Some(manifest) => Report::Available {
                postponed: Choices::load(&self.data).postpones(&manifest.version, now()),
                version: manifest.version,
                notes: manifest.notes,
                security: manifest.security,
            },
        })
    }

    async fn fetch(&self, kind: Kind) -> Result<Option<Package>> {
        let Some(manifest) = self.newer().await? else {
            return Ok(None);
        };
        let entry = manifest
            .files
            .iter()
            .find(|entry| entry.platform == self.platform && entry.kind == kind)
            .with_context(|| format!("this update has no file for {}", self.platform))?;
        ensure!(
            is_file_name(&entry.name) && is_hash(&entry.sha256),
            "the update description names a file that cannot be used"
        );
        let folder = self.data.join("updates");
        fs::create_dir_all(&folder)?;
        ensure!(
            !fs::symlink_metadata(&folder)?.is_symlink(),
            "{} is a link; remove it and run this again",
            folder.display()
        );
        let ready = folder.join(&entry.name);
        let part = folder.join(format!("{}.part", entry.sha256));
        remove_others(&folder, &[&ready, &part])?;
        let package = Package {
            version: manifest.version.clone(),
            path: ready.clone(),
            sha256: entry.sha256.clone(),
        };
        if verified(&ready, entry).unwrap_or(false) {
            return Ok(Some(package));
        }
        match &self.source {
            Source::Web(_) => self.download(entry, &part).await?,
            Source::File(path) => {
                ensure_space(&folder, entry.size)?;
                fs::copy(path.with_file_name(&entry.name), &part)
                    .with_context(|| format!("{} must lie next to {MANIFEST}", entry.name))?;
            }
        }
        if !verified(&part, entry)? {
            fs::remove_file(&part)?;
            bail!(NOT_SIGNED);
        }
        fs::rename(&part, &ready)?;
        Ok(Some(package))
    }

    async fn download(&self, entry: &Entry, part: &Path) -> Result<()> {
        let mut have = fs::metadata(part).map_or(0, |file| file.len());
        if have > entry.size {
            have = 0;
        }
        if have == entry.size {
            return Ok(());
        }
        ensure_space(part.parent().unwrap_or(&self.data), entry.size - have)?;
        let mut request = self.client()?.get(&entry.url);
        if have > 0 {
            request = request.header(header::RANGE, format!("bytes={have}-"));
        }
        let mut answer = request.send().await.context(UNREACHABLE)?;
        let resumed = answer.status() == StatusCode::PARTIAL_CONTENT
            && answer
                .headers()
                .get(header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|range| range.starts_with(&format!("bytes {have}-")));
        if !resumed {
            ensure!(
                answer.status() == StatusCode::OK,
                "the update server answered {}",
                answer.status()
            );
            have = 0;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(resumed)
            .truncate(!resumed)
            .open(part)?;
        while let Some(chunk) = answer.chunk().await.context(STOPPED)? {
            have += chunk.len() as u64;
            ensure!(have <= entry.size, "the update server sent too much");
            file.write_all(&chunk)
                .context("the download could not be written to disk")?;
        }
        ensure!(have == entry.size, STOPPED);
        file.sync_all()?;
        Ok(())
    }

    async fn apply(&self, install: &Path) -> Result<Report> {
        ensure_release_folder(install)?;
        let Some(package) = self.fetch(Kind::Archive).await? else {
            return Ok(Report::Current {
                version: self.current.clone(),
            });
        };
        install_archive(&package.path, &package.sha256, install, |folder| {
            fs4::available_space(folder)
        })?;
        Ok(Report::Installed {
            version: package.version,
        })
    }

    async fn small(&self, url: &str) -> Result<Vec<u8>> {
        let mut answer = self
            .client()?
            .get(url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .context(UNREACHABLE)?;
        let mut text = Vec::new();
        while let Some(chunk) = answer.chunk().await.context(UNREACHABLE)? {
            text.extend_from_slice(&chunk);
            ensure!(
                text.len() <= MANIFEST_LIMIT,
                "the update server sent too much"
            );
        }
        Ok(text)
    }

    fn client(&self) -> Result<Client> {
        let encrypted = matches!(&self.source, Source::Web(url) if url.starts_with("https://"));
        Ok(Client::builder()
            .https_only(encrypted)
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(60))
            .user_agent(format!(
                "lumen/{} ({}; {})",
                self.current,
                self.platform,
                self.channel.name()
            ))
            .build()?)
    }
}

const UNREACHABLE: &str = "the update server could not be reached; this version keeps working";
const NOT_SIGNED: &str = "the downloaded file is not the signed one; nothing was changed";
const STOPPED: &str = "the download stopped; run it again and it continues where it stopped";

fn signature_of(manifest: &Path) -> PathBuf {
    let mut name = manifest.as_os_str().to_os_string();
    name.push(".sig");
    name.into()
}

fn read_small(path: &Path) -> Result<Vec<u8>> {
    let size = fs::metadata(path)
        .with_context(|| format!("{} cannot be read", path.display()))?
        .len();
    ensure!(
        size <= MANIFEST_LIMIT as u64,
        "{} is too large",
        path.display()
    );
    Ok(fs::read(path)?)
}

fn is_file_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':'])
}

fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn verified(path: &Path, entry: &Entry) -> Result<bool> {
    if fs::metadata(path)?.len() != entry.size {
        return Ok(false);
    }
    Ok(sha256_file(path)?.eq_ignore_ascii_case(&entry.sha256))
}

fn remove_others(folder: &Path, kept: &[&Path]) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let (path, kind) = (entry.path(), entry.file_type()?);
        if kind.is_symlink() || (kind.is_file() && !kept.contains(&path.as_path())) {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

fn ensure_space(folder: &Path, needed: u64) -> Result<()> {
    ensure_fits(needed, fs4::available_space(folder)?)
}

fn ensure_fits(needed: u64, free: u64) -> Result<()> {
    ensure!(
        free >= needed,
        "not enough disk space for the update: {} MB are needed and {} MB are free",
        needed.div_ceil(1 << 20),
        free >> 20
    );
    Ok(())
}

fn program_name() -> String {
    format!("lumen{}", std::env::consts::EXE_SUFFIX)
}

fn ensure_release_folder(folder: &Path) -> Result<()> {
    let desktop = format!("lumen-desktop{}", std::env::consts::EXE_SUFFIX);
    ensure!(
        !folder.join(desktop).exists(),
        "this program belongs to the desktop app; update it in the app"
    );
    ensure!(
        ["configs", "web"]
            .iter()
            .all(|name| folder.join(name).is_dir())
            && folder.join("THIRD-PARTY-LICENSES.txt").is_file(),
        "{} was not installed from a release package; update it the way it was installed",
        folder.display()
    );
    Ok(())
}

fn install_archive(
    archive: &Path,
    sha256: &str,
    install: &Path,
    free: impl Fn(&Path) -> io::Result<u64>,
) -> Result<()> {
    let staging = install.join(STAGING);
    remove_folder(&staging)?;
    ensure_fits(
        fs::metadata(archive)?.len().saturating_mul(4),
        free(install)?,
    )?;
    fs::create_dir(&staging)?;
    let installed = install_through(&staging, archive, sha256, install);
    remove_folder(&staging)?;
    installed
}

fn install_through(staging: &Path, archive: &Path, sha256: &str, install: &Path) -> Result<()> {
    let own = staging.join("archive");
    io::copy(&mut File::open(archive)?, &mut File::create_new(&own)?)?;
    ensure!(sha256_file(&own)?.eq_ignore_ascii_case(sha256), NOT_SIGNED);
    let files = staging.join("files");
    fs::create_dir(&files)?;
    unpack(&own, &files)?;
    let package = fs::read_dir(&files)?
        .next()
        .context("the update package is empty")??
        .path();
    ensure!(
        package.join(program_name()).is_file(),
        "the update package holds no program"
    );
    let names = fs::read_dir(&package)?
        .map(|entry| Ok(entry?.file_name()))
        .collect::<io::Result<Vec<_>>>()?;
    swap(&names, &package, install, |old, new| fs::rename(old, new))
}

fn unpack(archive: &Path, into: &Path) -> Result<()> {
    let tar = match std::env::var_os("SystemRoot") {
        Some(root) if cfg!(windows) => Path::new(&root).join("System32").join("tar.exe"),
        _ => PathBuf::from("tar"),
    };
    let status = Command::new(tar)
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .status()
        .context("the update package needs the tar program")?;
    ensure!(status.success(), "the update package could not be unpacked");
    Ok(())
}

fn swap(
    names: &[OsString],
    from: &Path,
    into: &Path,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<()> {
    let previous = into.join(PREVIOUS);
    forget_previous(&previous)?;
    fs::create_dir(&previous)?;
    let mut moved = Vec::new();
    let result = names
        .iter()
        .try_for_each(|name| {
            let target = into.join(name);
            if target.exists() {
                rename(&target, &previous.join(name))?;
            }
            moved.push(name);
            rename(&from.join(name), &target)
        })
        .and_then(|()| fs::write(previous.join(COMPLETE), ""));
    let Err(error) = result else {
        return Ok(());
    };
    let mut stuck = Vec::new();
    for name in moved.into_iter().rev() {
        let (old, target) = (previous.join(name), into.join(name));
        let put_back = || {
            if target.exists() {
                rename(&target, &from.join(name))?;
            }
            if old.exists() {
                rename(&old, &target)?;
            }
            io::Result::Ok(())
        };
        if let Err(error) = put_back() {
            stuck.push(format!("{} ({error})", name.display()));
        }
    }
    let error = anyhow::Error::new(error);
    if stuck.is_empty() {
        let _ = fs::remove_dir(&previous);
        return Err(
            error.context("the new version could not be put in place; the old one was kept")
        );
    }
    Err(error.context(format!(
        "the new version could not be put in place, and these files could not be put back: {}; the old ones are in {}",
        stuck.join(", "),
        previous.display()
    )))
}

fn forget_previous(previous: &Path) -> Result<()> {
    if previous.join(COMPLETE).exists() {
        for entry in fs::read_dir(previous)? {
            let entry = entry?;
            if entry.file_name() == COMPLETE {
                continue;
            }
            if entry.file_type()?.is_dir() {
                remove_folder(&entry.path())?;
            } else {
                remove_file(&entry.path())?;
            }
        }
    } else if previous.exists() {
        ensure!(
            fs::read_dir(previous)?.next().is_none(),
            "{} holds old files that an earlier update could not put back; move them back into the folder above it, then run this again",
            previous.display()
        );
    }
    remove_folder(previous)
}

fn remove_folder(folder: &Path) -> Result<()> {
    removed(fs::remove_dir_all(folder), folder)
}

fn remove_file(file: &Path) -> Result<()> {
    removed(fs::remove_file(file), file)
}

fn removed(result: io::Result<()>, path: &Path) -> Result<()> {
    match result {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("{} cannot be removed", path.display()))
        }
        _ => Ok(()),
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn public_key(text: &str) -> Result<Vec<u8>> {
    let key = hex::decode(text.trim()).context("LUMEN_UPDATE_KEY is not hexadecimal")?;
    ensure!(key.len() == 32, "LUMEN_UPDATE_KEY is not 32 bytes");
    Ok(key)
}

pub async fn run(args: &UpdateArgs, data: PathBuf) -> Result<()> {
    let mut choices = Choices::load(&data);
    if let Some(channel) = args.channel {
        choices.channel = channel;
        choices.save(&data)?;
    }
    if args.skip.is_some() || args.later {
        if let Some(version) = &args.skip {
            choices.skipped = Some(version.clone());
        }
        if args.later {
            choices.later_until = Some(now() + REMIND_AFTER);
        }
        return choices.save(&data);
    }
    let Some(key) = KEY.filter(|key| !key.is_empty()) else {
        return print(&Report::Off, args.json);
    };
    let updater = Updater {
        key: public_key(key)?,
        current: Version::parse(env!("CARGO_PKG_VERSION"))?,
        platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        channel: choices.channel,
        source: match &args.file {
            Some(path) => Source::File(path.clone()),
            None => Source::Web(choices.channel.address()),
        },
        data,
    };
    let report = if args.apply {
        ensure!(
            args.kind == Kind::Archive,
            "only the command line package installs itself from here"
        );
        let program = std::env::current_exe()?;
        updater
            .apply(program.parent().context("the program has no folder")?)
            .await?
    } else if args.download {
        match updater.fetch(args.kind).await? {
            Some(package) => Report::Ready {
                version: package.version,
                path: std::path::absolute(package.path)?,
                sha256: package.sha256,
            },
            None => Report::Current {
                version: updater.current.clone(),
            },
        }
    } else {
        updater.check().await?
    };
    print(&report, args.json)
}

fn print(report: &Report, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string(report)?);
        return Ok(());
    }
    match report {
        Report::Off => println!("updates are not set up in this build"),
        Report::Current { version } => println!("Lumen {version} is the newest version"),
        Report::Available {
            version,
            notes,
            security,
            ..
        } => {
            let fix = if *security {
                " (fixes a security problem)"
            } else {
                ""
            };
            println!("Lumen {version} is available{fix}");
            if !notes.is_empty() {
                println!("{notes}");
            }
            println!("Install it with `lumen update --apply`. {SENDS}");
        }
        Report::Ready { version, path, .. } => {
            println!("Lumen {version} is verified at {}", path.display());
        }
        Report::Installed { version } => println!(
            "Lumen {version} is installed; restart any running server. The old files are in {PREVIOUS}"
        ),
    }
    Ok(())
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
