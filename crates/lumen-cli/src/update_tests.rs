use std::io::{BufRead, BufReader};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::{Arc, Mutex};

use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use super::*;

const PLATFORM: &str = "test-system";
const PACKAGE: &str = "lumen-9.0.0.tar.gz";

#[derive(Default)]
struct Served {
    manifest: Vec<u8>,
    signature: Vec<u8>,
    package: Vec<u8>,
    cut_after: Option<usize>,
    ignore_ranges: bool,
    moved_to: Option<String>,
    asked: Vec<String>,
}

struct Lab {
    folder: TempDir,
    signer: Ed25519KeyPair,
    served: Arc<Mutex<Served>>,
    address: String,
}

impl Lab {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let generated = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let signer = Ed25519KeyPair::from_pkcs8(generated.as_ref()).unwrap();
        let served = Arc::new(Mutex::new(Served::default()));
        let address = serve(served.clone());
        let lab = Self {
            folder,
            signer,
            served,
            address,
        };
        lab.install_old();
        let package = lab.package();
        lab.publish(&package, |_| {});
        lab
    }

    fn install(&self) -> PathBuf {
        self.folder.path().join("install")
    }

    fn data(&self) -> PathBuf {
        self.folder.path().join("data")
    }

    fn install_old(&self) {
        let install = self.install();
        fs::create_dir_all(install.join("configs")).unwrap();
        fs::create_dir_all(install.join("web")).unwrap();
        fs::write(install.join("configs/answer"), "old").unwrap();
        fs::write(install.join("THIRD-PARTY-LICENSES.txt"), "old").unwrap();
        fs::write(install.join(program_name()), "old").unwrap();
    }

    fn package(&self) -> Vec<u8> {
        let source = self.folder.path().join("source");
        let package = source.join("lumen-9.0.0");
        fs::create_dir_all(package.join("configs")).unwrap();
        fs::write(package.join("configs/answer"), "new").unwrap();
        fs::write(package.join("THIRD-PARTY-LICENSES.txt"), "new").unwrap();
        fs::write(package.join(program_name()), "new").unwrap();
        let archive = self.folder.path().join(PACKAGE);
        pack(&archive, &source);
        fs::read(archive).unwrap()
    }

    fn publish(&self, package: &[u8], change: impl FnOnce(&mut serde_json::Value)) {
        let mut manifest = serde_json::json!({
            "version": "9.0.0",
            "channel": "stable",
            "notes": "Faster answers.",
            "security": true,
            "files": [{
                "platform": PLATFORM,
                "kind": "archive",
                "name": PACKAGE,
                "url": format!("{}/{PACKAGE}", self.address),
                "sha256": hex::encode(Sha256::digest(package)),
                "size": package.len(),
            }],
        });
        change(&mut manifest);
        let mut served = self.served.lock().unwrap();
        served.manifest = serde_json::to_vec(&manifest).unwrap();
        served.signature = self.signer.sign(&served.manifest).as_ref().to_vec();
        served.package = package.to_vec();
    }

    fn updater(&self, source: Source) -> Updater {
        Updater {
            data: self.data(),
            key: self.signer.public_key().as_ref().to_vec(),
            current: Version::new(1, 0, 0),
            platform: PLATFORM.to_string(),
            channel: Channel::Stable,
            source,
        }
    }

    fn online(&self) -> Updater {
        self.updater(Source::Web(format!("{}/{MANIFEST}", self.address)))
    }

    fn package_requests(&self) -> Vec<String> {
        let served = self.served.lock().unwrap();
        served
            .asked
            .iter()
            .filter(|asked| asked.starts_with(PACKAGE))
            .cloned()
            .collect()
    }

    fn assert_old_version(&self) {
        for file in [
            "configs/answer",
            "THIRD-PARTY-LICENSES.txt",
            &program_name(),
        ] {
            assert_eq!(
                fs::read_to_string(self.install().join(file)).unwrap(),
                "old",
                "{file}"
            );
        }
        assert!(!self.data().join("updates").join(PACKAGE).exists());
    }

    async fn refused(&self, updater: Updater) -> String {
        let error = updater.apply(&self.install()).await.unwrap_err();
        self.assert_old_version();
        format!("{error:#}")
    }
}

fn pack(archive: &Path, source: &Path) {
    let tar = match std::env::var_os("SystemRoot") {
        Some(root) if cfg!(windows) => Path::new(&root).join("System32").join("tar.exe"),
        _ => PathBuf::from("tar"),
    };
    let status = Command::new(tar)
        .arg("-czf")
        .arg(archive)
        .arg("-C")
        .arg(source)
        .arg("lumen-9.0.0")
        .status()
        .unwrap();
    assert!(status.success());
}

fn serve(served: Arc<Mutex<Served>>) -> String {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            let mut lines = BufReader::new(stream.try_clone().unwrap())
                .lines()
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty());
            let Some(first) = lines.next() else {
                continue;
            };
            let range = lines.find_map(|line| {
                let line = line.to_ascii_lowercase();
                let value = line.strip_prefix("range: bytes=")?;
                value.strip_suffix('-')?.parse::<usize>().ok()
            });
            let name = first
                .split(' ')
                .nth(1)
                .unwrap_or("")
                .trim_start_matches('/');
            let mut served = served.lock().unwrap();
            served
                .asked
                .push(format!("{name} from {}", range.unwrap_or(0)));
            if let Some(host) = served.moved_to.as_ref().filter(|_| name == PACKAGE) {
                let head = format!(
                    "HTTP/1.1 302 Found\r\nLocation: {host}/{PACKAGE}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(head.as_bytes());
                continue;
            }
            let body = match name {
                MANIFEST => served.manifest.clone(),
                "latest.json.sig" => served.signature.clone(),
                _ => served.package.clone(),
            };
            let start = range.filter(|_| !served.ignore_ranges);
            let status = match start {
                Some(start) => format!(
                    "206 Partial Content\r\nContent-Range: bytes {start}-{}/{}",
                    body.len() - 1,
                    body.len()
                ),
                None => "200 OK".to_string(),
            };
            let body = &body[start.unwrap_or(0)..];
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let sent = served
                .cut_after
                .filter(|_| name == PACKAGE)
                .map_or(body.len(), |cut| cut.min(body.len()));
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body[..sent]);
        }
    });
    address
}

#[tokio::test]
async fn a_signed_update_replaces_the_files_and_keeps_the_old_ones() {
    let lab = Lab::new();
    assert_eq!(
        lab.online().check().await.unwrap(),
        Report::Available {
            version: Version::new(9, 0, 0),
            notes: "Faster answers.".to_string(),
            security: true,
            postponed: false,
        }
    );
    lab.online().apply(&lab.install()).await.unwrap();
    for file in [
        "configs/answer",
        "THIRD-PARTY-LICENSES.txt",
        &program_name(),
    ] {
        let read = |folder: PathBuf| fs::read_to_string(folder.join(file)).unwrap();
        assert_eq!(read(lab.install()), "new");
        assert_eq!(read(lab.install().join(PREVIOUS)), "old");
    }
    assert!(!lab.install().join(STAGING).exists());
}

#[tokio::test]
async fn a_wrong_signature_changes_nothing() {
    let lab = Lab::new();
    lab.served.lock().unwrap().signature[0] ^= 1;
    let error = lab.refused(lab.online()).await;
    assert!(error.contains("wrong signature"), "{error}");
    assert!(lab.package_requests().is_empty());

    let package = lab.package();
    lab.publish(&package, |_| {});
    let mut stranger = lab.online();
    stranger.key = Lab::new().signer.public_key().as_ref().to_vec();
    let error = lab.refused(stranger).await;
    assert!(error.contains("wrong signature"), "{error}");
}

#[tokio::test]
async fn a_file_that_is_not_the_signed_one_is_thrown_away() {
    let lab = Lab::new();
    lab.served.lock().unwrap().package[20] ^= 1;
    let error = lab.refused(lab.online()).await;
    assert!(error.contains("not the signed one"), "{error}");
    assert_eq!(fs::read_dir(lab.data().join("updates")).unwrap().count(), 0);
}

#[tokio::test]
async fn a_broken_download_continues_where_it_stopped() {
    let lab = Lab::new();
    lab.served.lock().unwrap().cut_after = Some(40);
    let error = lab.refused(lab.online()).await;
    assert!(error.contains("continues where it stopped"), "{error}");

    lab.served.lock().unwrap().cut_after = None;
    lab.online().apply(&lab.install()).await.unwrap();
    assert_eq!(
        lab.package_requests(),
        [format!("{PACKAGE} from 0"), format!("{PACKAGE} from 40")]
    );
}

#[tokio::test]
async fn a_server_that_cannot_continue_sends_the_file_again() {
    let lab = Lab::new();
    lab.served.lock().unwrap().cut_after = Some(40);
    lab.refused(lab.online()).await;
    {
        let mut served = lab.served.lock().unwrap();
        served.cut_after = None;
        served.ignore_ranges = true;
    }
    lab.online().apply(&lab.install()).await.unwrap();
}

#[tokio::test]
async fn without_internet_the_old_version_stays() {
    let lab = Lab::new();
    let closed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap();
    let source = Source::Web(format!("http://{closed}/{MANIFEST}"));
    let error = lab.refused(lab.updater(source)).await;
    assert!(error.contains("could not be reached"), "{error}");
}

#[tokio::test]
async fn without_disk_space_nothing_is_downloaded() {
    let lab = Lab::new();
    let package = lab.package();
    lab.publish(&package, |manifest| {
        manifest["files"][0]["size"] = (1u64 << 60).into();
    });
    let error = lab.refused(lab.online()).await;
    assert!(error.contains("not enough disk space"), "{error}");
    assert!(lab.package_requests().is_empty());
}

#[tokio::test]
async fn a_server_cannot_send_more_than_was_signed() {
    let lab = Lab::new();
    lab.served.lock().unwrap().package.push(0);
    let error = lab.refused(lab.online()).await;
    assert!(error.contains("sent too much"), "{error}");
    lab.served.lock().unwrap().manifest = vec![b' '; MANIFEST_LIMIT + 1];
    let error = lab.refused(lab.online()).await;
    assert!(error.contains("sent too much"), "{error}");
}

#[tokio::test]
async fn only_a_newer_version_of_the_followed_channel_is_offered() {
    let lab = Lab::new();
    let package = lab.package();
    for version in ["1.0.0", "0.9.0"] {
        lab.publish(&package, |manifest| manifest["version"] = version.into());
        assert_eq!(
            lab.online().check().await.unwrap(),
            Report::Current {
                version: Version::new(1, 0, 0)
            }
        );
    }
    lab.publish(&package, |manifest| manifest["channel"] = "preview".into());
    assert!(lab.refused(lab.online()).await.contains("preview channel"));
    lab.publish(&package, |manifest| {
        manifest["minimum_version"] = "2.0.0".into();
    });
    assert!(
        lab.refused(lab.online())
            .await
            .contains("install 2.0.0 first")
    );
}

#[tokio::test]
async fn a_file_name_cannot_leave_the_update_folder() {
    let lab = Lab::new();
    let package = lab.package();
    for name in ["../lumen", "/lumen", "..\\lumen", "C:lumen", "..", ""] {
        lab.publish(&package, |manifest| {
            manifest["files"][0]["name"] = name.into();
        });
        assert!(lab.refused(lab.online()).await.contains("cannot be used"));
    }
}

#[tokio::test]
async fn another_host_can_send_only_the_signed_file() {
    let lab = Lab::new();
    let other = Lab::new();
    let package = lab.served.lock().unwrap().package.clone();
    let mut changed = package.clone();
    changed[20] ^= 1;
    other.served.lock().unwrap().package = changed;
    lab.served.lock().unwrap().moved_to = Some(other.address.clone());
    let error = lab.refused(lab.online()).await;
    assert!(error.contains("not the signed one"), "{error}");
    assert_eq!(other.package_requests().len(), 1);

    other.served.lock().unwrap().package = package;
    lab.online().apply(&lab.install()).await.unwrap();
}

#[tokio::test]
async fn an_encrypted_source_never_leads_to_an_open_connection() {
    let lab = Lab::new();
    let entry = Entry {
        platform: PLATFORM.to_string(),
        kind: Kind::Archive,
        name: PACKAGE.to_string(),
        url: format!("{}/{PACKAGE}", lab.address),
        sha256: String::new(),
        size: lab.package().len() as u64,
    };
    let updater = lab.updater(Source::Web(format!("https://localhost/{MANIFEST}")));
    let part = lab.folder.path().join("part");
    assert!(updater.download(&entry, &part).await.is_err());
    assert!(lab.package_requests().is_empty());
}

#[tokio::test]
async fn a_file_changed_after_its_check_is_not_installed() {
    let lab = Lab::new();
    let package = lab.online().fetch(Kind::Archive).await.unwrap().unwrap();
    let source = lab.folder.path().join("source/lumen-9.0.0");
    fs::write(source.join(program_name()), "swapped").unwrap();
    let swapped = lab.folder.path().join("swapped.tar.gz");
    pack(&swapped, &lab.folder.path().join("source"));
    fs::rename(&swapped, &package.path).unwrap();
    let error = install_archive(&package.path, &package.sha256, &lab.install(), |_| {
        Ok(u64::MAX)
    })
    .unwrap_err();
    assert!(error.to_string().contains("not the signed one"), "{error}");
    assert_eq!(
        fs::read_to_string(lab.install().join(program_name())).unwrap(),
        "old"
    );
    assert!(!lab.install().join(STAGING).exists());
}

#[cfg(unix)]
#[tokio::test]
async fn links_in_the_update_folder_are_not_followed() {
    use std::os::unix::fs::symlink;

    let lab = Lab::new();
    let home = lab.folder.path().join("home");
    let letter = home.join("letter");
    fs::create_dir(&home).unwrap();
    fs::write(&letter, "mine").unwrap();
    let updates = lab.data().join("updates");
    fs::create_dir(lab.data()).unwrap();
    symlink(&home, &updates).unwrap();
    let error = lab.refused(lab.online()).await;
    assert!(error.contains("is a link"), "{error}");
    assert_eq!(fs::read_to_string(&letter).unwrap(), "mine");

    fs::remove_file(&updates).unwrap();
    fs::create_dir(&updates).unwrap();
    let hash = hex::encode(Sha256::digest(&lab.served.lock().unwrap().package));
    symlink(&letter, updates.join(format!("{hash}.part"))).unwrap();
    symlink(&letter, lab.data().join("update.json.new")).unwrap();
    lab.online().apply(&lab.install()).await.unwrap();
    Choices::default().save(&lab.data()).unwrap();
    assert_eq!(fs::read_to_string(&letter).unwrap(), "mine");
}

#[tokio::test]
async fn an_update_installs_from_a_signed_file() {
    let lab = Lab::new();
    let stick = lab.folder.path().join("stick");
    fs::create_dir(&stick).unwrap();
    {
        let served = lab.served.lock().unwrap();
        fs::write(stick.join(MANIFEST), &served.manifest).unwrap();
        fs::write(stick.join("latest.json.sig"), &served.signature).unwrap();
        fs::write(stick.join(PACKAGE), &served.package[1..]).unwrap();
    }
    let from_stick = || lab.updater(Source::File(stick.join(MANIFEST)));
    assert!(
        lab.refused(from_stick())
            .await
            .contains("not the signed one")
    );

    fs::write(stick.join(PACKAGE), &lab.served.lock().unwrap().package).unwrap();
    let package = lab.served.lock().unwrap().package.clone();
    from_stick().apply(&lab.install()).await.unwrap();

    lab.install_old();
    fs::remove_dir_all(lab.data()).unwrap();
    lab.publish(&package, |manifest| {
        manifest["files"][0]["size"] = (1u64 << 60).into();
    });
    {
        let served = lab.served.lock().unwrap();
        fs::write(stick.join(MANIFEST), &served.manifest).unwrap();
        fs::write(stick.join("latest.json.sig"), &served.signature).unwrap();
    }
    let error = lab.refused(from_stick()).await;
    assert!(error.contains("not enough disk space"), "{error}");
    assert!(lab.package_requests().is_empty());
}

#[test]
fn a_skipped_or_postponed_version_is_not_offered_again_too_soon() {
    let folder = tempfile::tempdir().unwrap();
    let version = Version::new(2, 0, 0);
    let choices = Choices {
        skipped: Some(version.clone()),
        later_until: None,
        ..Choices::default()
    };
    choices.save(folder.path()).unwrap();
    let kept = Choices::load(folder.path());
    assert!(kept.postpones(&version, 0));
    assert!(!kept.postpones(&Version::new(2, 0, 1), 0));
    let later = Choices {
        later_until: Some(100),
        ..Choices::default()
    };
    assert!(later.postpones(&version, 99));
    assert!(!later.postpones(&version, 100));
}

#[tokio::test]
async fn a_check_says_that_a_version_was_skipped() {
    let lab = Lab::new();
    let choices = Choices {
        skipped: Some(Version::new(9, 0, 0)),
        ..Choices::default()
    };
    choices.save(&lab.data()).unwrap();
    let report = lab.online().check().await.unwrap();
    assert!(
        matches!(
            report,
            Report::Available {
                postponed: true,
                ..
            }
        ),
        "{report:?}"
    );
}

#[test]
fn a_replacement_that_fails_halfway_puts_the_old_files_back() {
    let lab = Lab::new();
    let new = lab.folder.path().join("new");
    fs::create_dir(&new).unwrap();
    fs::write(new.join(program_name()), "new").unwrap();
    fs::write(new.join("added"), "new").unwrap();
    let names = [
        program_name().into(),
        "added".into(),
        "THIRD-PARTY-LICENSES.txt".into(),
    ];
    assert!(
        swap(&names, &new, &lab.install(), |old, new| fs::rename(
            old, new
        ))
        .is_err()
    );
    lab.assert_old_version();
    assert!(!lab.install().join("added").exists());
}

#[test]
fn an_old_file_that_cannot_be_put_back_is_named_and_never_deleted() {
    let lab = Lab::new();
    let new = lab.folder.path().join("new");
    fs::create_dir(&new).unwrap();
    let licences = "THIRD-PARTY-LICENSES.txt";
    fs::write(new.join(program_name()), "new").unwrap();
    fs::write(new.join(licences), "new").unwrap();
    let names = [program_name().into(), licences.into(), "missing".into()];
    let stuck = lab.install().join(PREVIOUS).join(licences);
    let error = swap(&names, &new, &lab.install(), |old, new| {
        if old == stuck {
            return Err(io::Error::other("in use"));
        }
        fs::rename(old, new)
    })
    .unwrap_err();
    let read = |file: &Path| fs::read_to_string(file).unwrap();
    assert_eq!(read(&lab.install().join(program_name())), "old");
    assert_eq!(read(&stuck), "old");
    let error = format!("{error:#}");
    assert!(error.contains(licences), "{error}");
    assert!(error.contains(PREVIOUS), "{error}");
    assert!(!error.contains(&format!("{}, ", program_name())), "{error}");

    fs::write(new.join(licences), "newer").unwrap();
    let again = swap(&[licences.into()], &new, &lab.install(), |old, new| {
        fs::rename(old, new)
    });
    assert!(again.is_err());
    assert_eq!(read(&stuck), "old");
}

#[tokio::test]
async fn a_second_update_replaces_the_files_kept_by_the_first() {
    let lab = Lab::new();
    lab.online().apply(&lab.install()).await.unwrap();
    lab.online().apply(&lab.install()).await.unwrap();
    let kept = lab.install().join(PREVIOUS).join(program_name());
    assert_eq!(fs::read_to_string(kept).unwrap(), "new");
}

#[tokio::test]
async fn without_disk_space_nothing_is_unpacked() {
    let lab = Lab::new();
    let package = lab.online().fetch(Kind::Archive).await.unwrap().unwrap();
    let needed = fs::metadata(&package.path).unwrap().len() * 4;
    let install =
        |free| install_archive(&package.path, &package.sha256, &lab.install(), |_| Ok(free));
    let error = install(needed - 1).unwrap_err();
    assert!(
        error.to_string().contains("not enough disk space"),
        "{error}"
    );
    assert_eq!(
        fs::read_to_string(lab.install().join(program_name())).unwrap(),
        "old"
    );
    assert!(!lab.install().join(STAGING).exists());
    install(needed).unwrap();
}

#[tokio::test]
async fn a_python_package_is_left_alone() {
    let lab = Lab::new();
    fs::remove_dir(lab.install().join("web")).unwrap();
    let error = lab.refused(lab.online()).await;
    assert!(error.contains("not installed from a release"), "{error}");
    assert!(lab.package_requests().is_empty());
}

#[tokio::test]
async fn a_folder_that_is_not_a_release_package_is_left_alone() {
    let lab = Lab::new();
    let desktop = lab
        .install()
        .join(format!("lumen-desktop{}", std::env::consts::EXE_SUFFIX));
    fs::write(&desktop, "window").unwrap();
    assert!(lab.refused(lab.online()).await.contains("desktop app"));
    fs::remove_file(desktop).unwrap();
    fs::remove_file(lab.install().join("THIRD-PARTY-LICENSES.txt")).unwrap();
    assert!(lab.online().apply(&lab.install()).await.is_err());
    assert!(lab.package_requests().is_empty());
}
