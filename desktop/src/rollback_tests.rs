use std::collections::BTreeMap;

use super::*;

type Files = BTreeMap<String, String>;

struct Computer {
    root: PathBuf,
    back: Rollback,
    kind: Kind,
}

impl Computer {
    fn new(name: &str, kind: Kind) -> Self {
        let root = std::env::temp_dir().join(format!("lumen-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        put(
            &root.join("data"),
            &[
                ("lumen.db", "old answers"),
                ("lumen.db-wal", "old log"),
                ("indexes/one/vectors", "old index"),
                ("desktop-settings", "keep-running=true"),
                ("server.log", "log"),
                ("updates/package", "package"),
            ],
        );
        let window = window_name();
        put(
            &root.join("program"),
            &[
                (window.as_str(), "old window"),
                ("lumen", "old lumen"),
                ("web/dist/index.html", "old page"),
            ],
        );
        fs::write(root.join("Lumen.AppImage"), "old image").unwrap();
        Self {
            back: Rollback::new(&root.join("data")).unwrap(),
            root,
            kind,
        }
    }

    fn state(&self) -> State {
        let program = match self.kind {
            Kind::Appimage => self.root.join("Lumen.AppImage"),
            Kind::Nsis => self.root.join("program"),
        };
        State::new("1.0.0", "2.0.0", self.kind, &program)
    }

    fn old_state(&self) -> Files {
        let mut files = files(&self.root);
        files.retain(|name, _| !name.starts_with("data-before-update") && !name.ends_with(PROBE));
        files
    }

    fn update_and_use(&self) {
        put(
            &self.root.join("data"),
            &[
                ("lumen.db", "new answers"),
                ("indexes/one/vectors", "new index"),
                ("indexes/two/vectors", "second index"),
                ("new-file", "made by the new version"),
            ],
        );
        fs::remove_file(self.root.join("data/lumen.db-wal")).unwrap();
        fs::write(self.root.join("Lumen.AppImage"), "new image").unwrap();
        put(
            &self.root.join("program"),
            &[
                ("lumen", "new lumen"),
                ("web/dist/index.html", "new page"),
                ("web/dist/new.js", "new script"),
                ("new.dll", "new library"),
            ],
        );
    }

    fn power_goes_after(&self, changes: u32) {
        self.back.disk.left.set(Some(changes));
    }

    fn power_is_back(&self) {
        self.back.disk.left.set(None);
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn put(folder: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let file = folder.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
}

fn files(folder: &Path) -> Files {
    let mut found = Files::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(folder).unwrap().to_str().unwrap();
                let text = fs::read_to_string(&path).unwrap();
                found.insert(name.replace('\\', "/"), text);
            }
        }
    }
    found
}

fn holds(files: &Files, text: &str) -> bool {
    files.values().any(|found| found == text)
}

#[test]
fn when_the_power_goes_while_the_copy_is_made_nothing_has_changed() {
    for kind in [Kind::Appimage, Kind::Nsis] {
        let mut cuts = 0;
        loop {
            let computer = Computer::new("cut-save", kind);
            let before = computer.old_state();
            computer.power_goes_after(cuts);
            let saved = computer.back.save(computer.state());
            assert_eq!(computer.old_state(), before, "after {cuts} changes");
            if saved.is_ok() && computer.back.disk.left.get() != Some(0) {
                break;
            }
            computer.power_is_back();
            computer.back.tidy();
            assert!(!computer.root.join("data").join(PROBE).exists());
            if let Some(state) = computer.back.state() {
                assert_eq!(state.step, Step::Prepared);
                computer.back.go_back().unwrap();
            } else {
                computer.back.save(computer.state()).unwrap();
            }
            assert_eq!(computer.old_state(), before, "after {cuts} changes");
            cuts += 1;
        }
        assert!(cuts > 15, "{cuts}");
    }
}

#[cfg(unix)]
#[test]
fn the_copy_is_never_easier_to_read_than_the_data_folder() {
    use std::os::unix::fs::PermissionsExt;

    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let mut cuts = 0;
    loop {
        let computer = Computer::new("rights", Kind::Appimage);
        let data = computer.root.join("data");
        for (folder, rights) in [("", 0o700), ("indexes", 0o710)] {
            fs::set_permissions(data.join(folder), fs::Permissions::from_mode(rights)).unwrap();
        }
        computer.power_goes_after(cuts);
        let saved = computer.back.save(computer.state());
        for copy in [computer.back.beside(".new"), computer.back.folder.clone()] {
            if exists(&copy) && !files(&copy).is_empty() {
                assert_eq!(mode(&copy), 0o700, "after {cuts} changes");
            }
        }
        if saved.is_ok() {
            assert_eq!(mode(&computer.back.folder.join("data/indexes")), 0o710);
            break;
        }
        cuts += 1;
    }
}

#[test]
fn when_the_power_goes_while_going_back_it_is_finished_later_and_nothing_is_lost() {
    for kind in [Kind::Appimage, Kind::Nsis] {
        for again in [1, 4, u32::MAX] {
            let mut finished = false;
            let mut cuts = 0;
            while !finished {
                let computer = Computer::new("cut-back", kind);
                let mut wanted = computer.old_state();
                computer.back.save(computer.state()).unwrap();
                computer.update_and_use();
                computer.back.step(Step::Returning).unwrap();
                match kind {
                    Kind::Appimage => wanted.append(
                        &mut files(&computer.root)
                            .into_iter()
                            .filter(|(name, _)| name.starts_with("program"))
                            .collect(),
                    ),
                    Kind::Nsis => drop(wanted.insert("Lumen.AppImage".into(), "new image".into())),
                }
                for changes in [cuts, again] {
                    computer.power_goes_after(changes);
                    let done = computer.back.go_back().is_ok();
                    finished |= done && changes == cuts;
                    let all = files(&computer.root);
                    for text in [
                        "old answers",
                        "new answers",
                        "old index",
                        "new index",
                        "second index",
                        "made by the new version",
                    ] {
                        assert!(holds(&all, text), "{text} is lost after {changes} changes");
                    }
                }
                computer.power_is_back();
                computer.back.go_back().unwrap();
                assert_eq!(computer.old_state(), wanted, "after {cuts} changes");
                assert_eq!(computer.back.state().unwrap().step, Step::Returned);
                let newer = files(&computer.back.newer_data());
                assert_eq!(newer["lumen.db"], "new answers");
                assert_eq!(newer["new-file"], "made by the new version");
                cuts += 1;
            }
            assert!(cuts > 15, "{cuts}");
        }
    }
}

#[test]
fn what_belongs_to_the_computer_and_not_to_the_copy_stays() {
    let computer = Computer::new("stays", Kind::Appimage);
    computer.back.save(computer.state()).unwrap();
    let copied = files(&computer.back.folder().join(DATA));
    assert!(!copied.contains_key("server.log") && !copied.contains_key("updates/package"));
    put(&computer.root.join("data"), &[("server.log", "newer log")]);
    computer.back.go_back().unwrap();
    let after = files(&computer.root.join("data"));
    assert_eq!(after["server.log"], "newer log");
    assert_eq!(after["updates/package"], "package");
}

#[test]
fn a_version_that_works_is_kept_even_when_the_disk_is_full() {
    let computer = Computer::new("keep", Kind::Appimage);
    computer.back.save(computer.state()).unwrap();
    computer.back.step(Step::Trying).unwrap();
    assert_eq!(computer.back.state().unwrap().step, Step::Trying);
    computer.power_goes_after(1);
    computer.back.keep().unwrap();
    computer.power_is_back();
    assert_eq!(computer.back.state().unwrap().step, Step::Kept);
}

#[test]
fn a_damaged_copy_changes_nothing() {
    let computer = Computer::new("damaged", Kind::Appimage);
    computer.back.save(computer.state()).unwrap();
    computer.update_and_use();
    let before = computer.old_state();
    fs::remove_file(computer.back.folder().join("data/lumen.db-wal")).unwrap();
    let error = computer.back.go_back().unwrap_err().to_string();
    assert!(error.contains("lumen.db-wal"), "{error}");
    assert_eq!(computer.old_state(), before);
}

#[test]
fn a_second_update_replaces_the_copy_of_the_first() {
    let computer = Computer::new("second", Kind::Appimage);
    computer.back.save(computer.state()).unwrap();
    computer.back.step(Step::Kept).unwrap();
    computer.update_and_use();
    computer.back.save(computer.state()).unwrap();
    let copied = files(&computer.back.folder().join(DATA));
    assert_eq!(copied["lumen.db"], "new answers");
    assert!(!copied.contains_key("lumen.db-wal"));
}

#[test]
fn data_open_in_a_running_lumen_is_seen() {
    let computer = Computer::new("open", Kind::Appimage);
    assert!(!computer.back.data_in_use());
    let log = File::options()
        .append(true)
        .open(computer.root.join("data/server.log"))
        .unwrap();
    #[cfg(unix)]
    log.try_lock().unwrap();
    assert!(computer.back.data_in_use());
    drop(log);
    put(&computer.root.join("data"), &[("owners/one", "")]);
    assert!(!computer.back.data_in_use());
    let owner = File::open(computer.root.join("data/owners/one")).unwrap();
    owner.try_lock().unwrap();
    assert!(computer.back.data_in_use());
}

#[cfg(windows)]
#[test]
fn a_step_is_written_once_another_program_has_read_the_state() {
    use std::os::windows::fs::OpenOptionsExt;

    const READ_AND_WRITE_ONLY: u32 = 3;

    let computer = Computer::new("read", Kind::Nsis);
    computer.back.save(computer.state()).unwrap();
    let reader = File::options()
        .read(true)
        .share_mode(READ_AND_WRITE_ONLY)
        .open(computer.back.folder().join(STATE))
        .unwrap();
    let reading = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        drop(reader);
    });
    computer.back.step(Step::Returning).unwrap();
    reading.join().unwrap();
    assert!(computer.back.state().unwrap().step == Step::Returning);
}
