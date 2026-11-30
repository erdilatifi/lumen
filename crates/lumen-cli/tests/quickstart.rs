use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const PAGES: [&str; 4] = ["cli.md", "proxy.md", "python.md", "action.md"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn page(name: &str) -> String {
    std::fs::read_to_string(root().join("docs/book/src/quickstart").join(name))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn example_paths(text: &str) -> BTreeSet<String> {
    text.match_indices("examples/")
        .map(|(at, _)| {
            text[at..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || "-_./".contains(*c))
                .collect::<String>()
                .trim_end_matches(['.', '/'])
                .to_string()
        })
        .collect()
}

fn subcommands(text: &str) -> BTreeSet<String> {
    text.match_indices("lumen ")
        .filter(|(at, _)| {
            text[..*at]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_ascii_alphanumeric() || "-_/".contains(c)))
        })
        .map(|(at, word)| {
            text[at + word.len()..]
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || *c == '-')
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

#[test]
fn every_page_has_at_most_five_steps() {
    for name in PAGES {
        let steps = page(name)
            .lines()
            .filter(|line| {
                line.split_once(". ")
                    .is_some_and(|(n, _)| n.parse::<u8>().is_ok())
            })
            .count();
        assert!((1..=5).contains(&steps), "{name} has {steps} steps");
    }
}

#[test]
fn every_named_example_exists() {
    for name in PAGES {
        for path in example_paths(&page(name)) {
            assert!(
                root().join(&path).exists(),
                "{name} names {path}, which does not exist"
            );
        }
    }
}

#[test]
fn every_named_subcommand_exists() {
    let words: BTreeSet<String> = PAGES
        .iter()
        .flat_map(|name| subcommands(&page(name)))
        .collect();
    assert!(words.contains("verify") && words.contains("pull"));
    for word in words {
        let status = Command::new(env!("CARGO_BIN_EXE_lumen"))
            .args([word.as_str(), "--help"])
            .output()
            .expect("run lumen")
            .status;
        assert!(status.success(), "lumen {word} is not a subcommand");
    }
}
