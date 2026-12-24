mod folder;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use folder::Lumen;
use lumen_store::Source;
use tokio::runtime::Runtime;

const FOLDERS: [&str; 4] = ["", "a/", "a/b/", "other/"];
const ENDINGS: [&str; 4] = ["md", "txt", "html", "rs"];
const SEEDS: std::ops::Range<u64> = 0..6;
const ROUNDS: usize = 10;
const LONG_SEEDS: std::ops::Range<u64> = 100..180;
const LONG_ROUNDS: usize = 40;
const SEARCHES: usize = 12;

struct Walk {
    random: fastrand::Rng,
    root: PathBuf,
    files: BTreeMap<String, String>,
    names: usize,
    words: usize,
    steps: Vec<String>,
}

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace().filter(|w| w.starts_with("word"))
}

impl Walk {
    fn new(seed: u64, root: PathBuf) -> Self {
        fs::create_dir_all(&root).unwrap();
        let mut walk = Self {
            random: fastrand::Rng::with_seed(seed),
            root,
            files: BTreeMap::new(),
            names: 0,
            words: 0,
            steps: vec![format!("seed {seed}")],
        };
        for _ in 0..30 {
            walk.add();
        }
        walk
    }

    fn new_path(&mut self) -> String {
        self.names += 1;
        let folder = self.random.choice(FOLDERS).unwrap();
        let ending = self.random.choice(ENDINGS).unwrap();
        format!("{folder}f{}.{ending}", self.names)
    }

    fn new_text(&mut self) -> String {
        let mut text = String::from("# Heading\n\n");
        for _ in 0..self.random.usize(1..60) {
            self.words += 1;
            text.push_str(&format!("This line is about word{}x here.\n", self.words));
        }
        text
    }

    fn any(&mut self) -> Option<String> {
        self.random.choice(self.files.keys()).cloned()
    }

    fn put(&mut self, path: String, text: String) {
        let file = self.root.join(&path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, &text).unwrap();
        self.files.insert(path, text);
    }

    fn add(&mut self) {
        let (path, text) = (self.new_path(), self.new_text());
        self.steps.push(format!("add {path}"));
        self.put(path, text);
    }

    fn change(&mut self) {
        let Some(path) = self.any() else { return };
        self.steps.push(format!("change {path}"));
        let text = self.new_text();
        self.put(path, text);
    }

    fn copy(&mut self) {
        let Some(from) = self.any() else { return };
        let to = self.new_path();
        self.steps.push(format!("copy {from} to {to}"));
        self.put(to, self.files[&from].clone());
    }

    fn delete(&mut self) {
        if self.files.len() < 3 {
            return;
        }
        let Some(path) = self.any() else { return };
        self.steps.push(format!("delete {path}"));
        fs::remove_file(self.root.join(&path)).unwrap();
        self.files.remove(&path);
    }

    fn rename(&mut self) {
        let Some(from) = self.any() else { return };
        let to = match self.random.u8(0..4) {
            0 => match self.any() {
                Some(other) if other != from => other,
                _ => return,
            },
            _ => self.new_path(),
        };
        self.steps.push(format!("rename {from} to {to}"));
        let file = self.root.join(&to);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::rename(self.root.join(&from), file).unwrap();
        let text = self.files.remove(&from).unwrap();
        self.files.insert(to, text);
    }

    fn swap(&mut self) {
        let (Some(one), Some(two)) = (self.any(), self.any()) else {
            return;
        };
        self.steps.push(format!("swap {one} and {two}"));
        let (first, second) = (self.files[&one].clone(), self.files[&two].clone());
        self.put(one, second);
        self.put(two, first);
    }

    fn step(&mut self) {
        match self.random.u8(0..12) {
            0..=2 => self.add(),
            3..=4 => self.change(),
            5 => self.copy(),
            6..=8 => self.delete(),
            9..=10 => self.rename(),
            _ => self.swap(),
        }
    }

    fn some_steps(&mut self) {
        for _ in 0..self.random.usize(1..10) {
            self.step();
        }
    }

    async fn some_time(&mut self) {
        let wait = Duration::from_micros(self.random.u64(0..60_000));
        self.steps.push(format!("wait {wait:?}"));
        tokio::time::sleep(wait).await;
    }

    fn gone(&mut self) -> Vec<String> {
        let here: BTreeSet<&str> = self.files.values().flat_map(|t| words_of(t)).collect();
        let mut gone: Vec<String> = (1..=self.words)
            .map(|n| format!("word{n}x"))
            .filter(|w| !here.contains(w.as_str()))
            .collect();
        self.random.shuffle(&mut gone);
        gone.truncate(SEARCHES);
        gone
    }
}

struct Server {
    runtime: Runtime,
    lumen: Lumen,
}

impl Server {
    fn start(dir: &Path) -> Self {
        let runtime = Runtime::new().unwrap();
        let lumen = Lumen::on(&runtime, dir);
        Self { runtime, lumen }
    }

    async fn end(mut self) {
        self.lumen.stop().await;
        self.lumen.kill(self.runtime).await;
    }

    async fn kill(self) {
        self.lumen.kill(self.runtime).await;
    }
}

async fn is_right(walk: &mut Walk, lumen: &Lumen, source: &Source) {
    let steps = walk.steps.join("\n");
    let content = lumen.content(source).await;
    let named = |path: &String| format!("notes/{path}");
    let paths: Vec<String> = walk.files.keys().map(named).collect();
    let stored: Vec<&String> = content.documents.keys().collect();
    assert_eq!(stored, paths.iter().collect::<Vec<_>>(), "{steps}");
    for (path, text) in &walk.files {
        let (.., stored, _) = &content.documents[&named(path)];
        let words: Vec<&str> = words_of(text).collect();
        assert_eq!(
            words_of(stored).collect::<Vec<_>>(),
            words,
            "{path}\n{steps}"
        );
    }
    for word in walk.gone() {
        assert!(!lumen.finds(&word).await, "{word} is found\n{steps}");
    }
}

async fn walk(seed: u64, rounds: usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut walk = Walk::new(seed, dir.path().join("notes"));
    let data = dir.path().join("data");
    let mut server = Server::start(&data);
    let source = server.lumen.connect(&walk.root);
    for _ in 0..rounds {
        walk.some_steps();
        let end = walk.random.u8(0..4);
        if end > 0 {
            server.lumen.ask_to_compare(&source);
            walk.some_time().await;
            if walk.random.bool() {
                walk.some_steps();
            }
        }
        if end == 2 {
            walk.steps.push("stop".into());
            server.end().await;
            server = Server::start(&data);
        } else if end == 3 {
            walk.steps.push("kill".into());
            server.kill().await;
            server = Server::start(&data);
        }
        let id = server.lumen.ask_to_compare(&source);
        server.lumen.finished(&id).await;
        walk.steps.push("compare".into());
        server.lumen.compare(&source).await;
        is_right(&mut walk, &server.lumen, &source).await;
    }
    println!("{}", walk.steps.join("\n"));
    server.lumen.equals_a_fresh_import(&source).await;
    server.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn random_steps_end_like_a_fresh_import() {
    for seed in SEEDS {
        walk(seed, ROUNDS).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "takes many minutes"]
async fn many_random_steps_end_like_a_fresh_import() {
    let seeds = match std::env::var("LUMEN_WATCH_SEED") {
        Ok(seed) => {
            let seed = seed.parse().unwrap();
            seed..seed + 1
        }
        Err(_) => LONG_SEEDS,
    };
    for seed in seeds {
        println!("seed {seed}");
        walk(seed, LONG_ROUNDS).await;
    }
}
