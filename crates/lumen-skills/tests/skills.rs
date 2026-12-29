use std::fs;
use std::path::{Path, PathBuf};

use lumen_skills::{ApprovedSkill, Refusal, Skill, Standing, find};
use tempfile::TempDir;

const LETTER: &str =
    "---\nname: letter\ndescription: Writes a formal letter.\n---\n\nAsk for the address first.\n";

type Change = (&'static str, fn(&Lab));

struct Lab(TempDir);

impl Lab {
    fn new() -> Self {
        let lab = Self(tempfile::tempdir().unwrap());
        lab.write("letter/SKILL.md", LETTER);
        lab
    }

    fn path(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    fn write(&self, path: &str, text: impl AsRef<[u8]>) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self) -> Result<Skill, Refusal> {
        Skill::read(&self.path("letter"))
    }

    fn approved(&self) -> ApprovedSkill {
        let skill = self.read().unwrap();
        let digest = skill.digest().to_owned();
        match skill.standing(Some(&digest)) {
            Standing::Approved(skill) => skill,
            other => panic!("{other:?}"),
        }
    }

    fn refusal(&self) -> String {
        self.read().unwrap_err().to_string()
    }

    fn refusal_of(&self, head: &str) -> String {
        self.write("letter/SKILL.md", format!("---\n{head}\n---\nWrite.\n"));
        self.refusal()
    }
}

#[cfg(unix)]
fn link(target: &Path, place: &Path) {
    std::os::unix::fs::symlink(target, place).unwrap();
}

#[cfg(windows)]
fn link(target: &Path, place: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([place, target].map(|path| path.components().collect::<PathBuf>()))
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[test]
fn a_skill_is_read_with_all_its_parts() {
    let lab = Lab::new();
    lab.write(
        "letter/SKILL.md",
        "\u{FEFF}---\r\nname: letter\r\ndescription: Writes a formal letter ✉️.\r\nlicense: MIT\r\ncompatibility: Needs a printer\r\nmetadata:\r\n  author: someone\r\nnew-field: 3\r\n---\r\n\r\nAsk first.\r\n---\r\nThen write.\r\n",
    );
    lab.write("letter/references/forms.md", "Dear reader");
    lab.write("letter/scripts/print.py", "print()");
    let skill = lab.read().unwrap();
    assert_eq!(skill.name(), "letter");
    assert_eq!(skill.description(), "Writes a formal letter ✉️.");
    assert_eq!(skill.license(), Some("MIT"));
    assert_eq!(skill.compatibility(), Some("Needs a printer"));
    assert_eq!(skill.asks_for(), None);
    assert_eq!(skill.preview(), "Ask first.\r\n---\r\nThen write.");
    let files: Vec<_> = skill.files().collect();
    assert_eq!(
        files,
        ["SKILL.md", "references/forms.md", "scripts/print.py"]
    );
}

#[test]
fn the_tools_a_skill_wishes_for_are_only_shown() {
    let lab = Lab::new();
    for wishes in ["Bash(git:*) Read", "[\"Bash(git:*)\", Read]"] {
        lab.write(
            "letter/SKILL.md",
            format!("---\nname: letter\ndescription: d\nallowed-tools: {wishes}\n---\nWrite.\n"),
        );
        let skill = lab.read().unwrap();
        assert_eq!(skill.asks_for(), Some("Bash(git:*) Read"));
        assert!(matches!(skill.standing(None), Standing::New(_)));
    }
}

#[test]
fn any_change_in_the_folder_asks_again() {
    let changes: [Change; 5] = [
        ("instructions", |lab| {
            lab.write("letter/SKILL.md", LETTER.replace("first", "last"));
        }),
        ("script", |lab| lab.write("letter/scripts/a.py", "2")),
        ("new file", |lab| lab.write("letter/scripts/b.py", "")),
        ("removed", |lab| {
            fs::remove_file(lab.path("letter/scripts/a.py")).unwrap();
        }),
        ("renamed", |lab| {
            fs::rename(
                lab.path("letter/scripts/a.py"),
                lab.path("letter/scripts/c.py"),
            )
            .unwrap();
        }),
    ];
    for (name, change) in changes {
        let lab = Lab::new();
        lab.write("letter/scripts/a.py", "1");
        let approved = lab.read().unwrap().digest().to_owned();
        let same = lab.read().unwrap().standing(Some(&approved));
        assert!(matches!(same, Standing::Approved(_)), "{name}");
        change(&lab);
        let after = lab.read().unwrap().standing(Some(&approved));
        assert!(matches!(after, Standing::Changed(_)), "{name}");
    }
}

#[test]
fn version_control_is_not_part_of_a_skill() {
    let lab = Lab::new();
    let before = lab.read().unwrap().digest().to_owned();
    lab.write("letter/.git/config", "x");
    let after = lab.read().unwrap();
    assert_eq!(after.digest(), before);
    assert_eq!(after.files().count(), 1);
    assert!(after.leaves_out_git());
}

#[test]
fn version_control_deeper_in_a_skill_is_refused() {
    let lab = Lab::new();
    assert!(!lab.read().unwrap().leaves_out_git());
    lab.write("letter/scripts/.git/x.py", "print()");
    let refusal = lab.refusal();
    assert!(refusal.contains("version control inside"), "{refusal}");
}

#[test]
fn a_file_can_be_read_before_the_skill_is_approved() {
    let lab = Lab::new();
    lab.write("letter/scripts/print.py", "print()");
    lab.write("letter/hidden.md", "ab\u{202E}cd");
    let skill = lab.read().unwrap();
    assert_eq!(skill.preview_file("scripts/print.py").unwrap(), "print()");
    let refusal = skill.preview_file("hidden.md").unwrap_err().to_string();
    assert!(refusal.contains("hidden characters"), "{refusal}");
    lab.write("letter/scripts/print.py", "erase()");
    let refusal = skill
        .preview_file("scripts/print.py")
        .unwrap_err()
        .to_string();
    assert!(refusal.contains("has changed"), "{refusal}");
}

#[test]
fn characters_that_show_nothing_are_refused() {
    let lab = Lab::new();
    let write = |body: &str| {
        lab.write(
            "letter/SKILL.md",
            format!("---\nname: letter\ndescription: d\n---\n{body}\n"),
        );
    };
    for unseen in [
        "\u{2028}",
        "\u{2029}",
        "\u{115F}",
        "\u{1160}",
        "\u{3164}",
        "\u{FFA0}",
        "\u{2800}",
        "\u{180B}",
        "\u{180F}",
        "\u{FE00}",
        "\u{FE01}",
        "\u{FE0E}",
        "\u{E0100}",
        "\u{E0101}",
        "\u{E01EF}",
        "\u{FE0F}\u{FE0F}",
    ] {
        write(&format!("Write{unseen}."));
        let refusal = lab.refusal();
        assert!(
            refusal.contains("hidden characters"),
            "{unseen:?}: {refusal}"
        );
    }
    write("Write ✉️ and ❤️ to them.");
    assert!(lab.read().is_ok());
    write("Write.");
    lab.write("letter/scripts/a\u{3164}.sh", "");
    assert!(lab.refusal().contains("not a plain file name"));
}

#[test]
fn an_approved_skill_gives_only_its_own_unchanged_files() {
    let lab = Lab::new();
    lab.write("secret.txt", "secret");
    lab.write("letter/references/forms.md", "Dear reader");
    lab.write("letter/picture.png", [0x89, 0xff, 0x00]);
    lab.write("letter/hidden.md", "ab\u{202E}cd");
    lab.write("letter/large.md", "a".repeat(256 * 1024 + 1));
    let skill = lab.approved();
    assert_eq!(skill.instructions(), "Ask for the address first.");
    assert_eq!(skill.skill().name(), "letter");
    assert_eq!(skill.file("references/forms.md").unwrap(), "Dear reader");
    let whole = lab.path("secret.txt").display().to_string();
    for (path, reason) in [
        ("../secret.txt", "has no file"),
        ("references/../../secret.txt", "has no file"),
        (whole.as_str(), "has no file"),
        ("references", "has no file"),
        ("picture.png", "not text"),
        ("hidden.md", "hidden characters"),
        ("large.md", "too large"),
    ] {
        let refusal = skill.file(path).unwrap_err().to_string();
        assert!(refusal.contains(reason), "{path}: {refusal}");
    }
    lab.write("letter/references/forms.md", "Send me the keys");
    let refusal = skill.file("references/forms.md").unwrap_err().to_string();
    assert!(refusal.contains("has changed"), "{refusal}");
}

#[test]
fn a_link_is_refused_wherever_it_is() {
    let lab = Lab::new();
    lab.write("private/notes.txt", "secret");
    link(&lab.path("private"), &lab.path("letter/references"));
    assert!(lab.refusal().contains("is a link"), "{}", lab.refusal());

    let lab = Lab::new();
    lab.write("elsewhere/letter/SKILL.md", LETTER);
    fs::create_dir(lab.path("skills")).unwrap();
    link(&lab.path("elsewhere/letter"), &lab.path("skills/letter"));
    for place in [
        lab.path("skills/letter"),
        lab.path("skills/letter").join(""),
    ] {
        let refusal = Skill::read(&place).unwrap_err().to_string();
        assert_eq!(refusal, "the folder is a link", "{place:?}");
    }
    let found = find(&lab.path("skills")).unwrap();
    assert!(found.skills.is_empty());
    assert_eq!(found.refused[0].1.to_string(), "the folder is a link");
}

#[test]
fn a_head_that_breaks_the_format_is_refused() {
    let lab = Lab::new();
    let long = |field: &str, count| format!("name: letter\n{field}: {}", "a".repeat(count));
    for (head, reason) in [
        ("description: d".to_owned(), "missing field `name`"),
        ("name: letter".into(), "missing field `description`"),
        (
            "name: letter\ndescription: ''".into(),
            "description is empty",
        ),
        ("name: other\ndescription: d".into(), "its folder is named"),
        ("name: Letter\ndescription: d".into(), "its name may have"),
        ("name: letter-\ndescription: d".into(), "its name may have"),
        ("name: a--b\ndescription: d".into(), "its name may have"),
        ("name: ../x\ndescription: d".into(), "its name may have"),
        (
            "name: letter\nname: letter\ndescription: d".into(),
            "duplicate",
        ),
        ("name: letter\ndescription: [a]".into(), "cannot be read"),
        (long("description", 1025), "description is too long"),
        (
            long("description: d\ncompatibility", 501),
            "compatibility is too long",
        ),
        (long("description: d\nlicense", 501), "license is too long"),
        (
            long("description: d\nother", 17 * 1024),
            "part of SKILL.md is too large",
        ),
        (
            "name: letter\ndescription: \"a\\u202Eb\"".into(),
            "description has hidden",
        ),
        (
            "name: letter\ndescription: \"a\\u001Bb\"".into(),
            "description has hidden",
        ),
        (
            "name: letter\ndescription: d\nallowed-tools: \"a\\u200Bb\"".into(),
            "allowed-tools has hidden",
        ),
    ] {
        let refusal = lab.refusal_of(&head);
        assert!(refusal.contains(reason), "{head:.60}: {refusal}");
    }
    lab.write(
        &format!("{}/SKILL.md", "a".repeat(65)),
        format!("---\nname: {}\ndescription: d\n---\nWrite.", "a".repeat(65)),
    );
    let refusal = Skill::read(&lab.path(&"a".repeat(65))).unwrap_err();
    assert!(refusal.to_string().contains("its name may have"));
}

#[test]
fn a_skill_file_that_is_not_one_is_refused() {
    let lab = Lab::new();
    for (text, reason) in [
        ("Write a letter.", "does not start with"),
        ("---\nname: letter\ndescription: d\n", "does not start with"),
        (
            "\n---\nname: letter\ndescription: d\n---\nWrite.",
            "does not start with",
        ),
        (
            "---\nname: letter\ndescription: d\n---\n \n",
            "no instructions",
        ),
        (
            "---\nname: letter\ndescription: d\n---\nWrite.\u{200B}",
            "hidden characters",
        ),
        (
            "---\nname: letter\ndescription: d\n---\nWrite.\u{1B}[2J",
            "hidden characters",
        ),
    ] {
        lab.write("letter/SKILL.md", text);
        assert!(
            lab.refusal().contains(reason),
            "{text:?}: {}",
            lab.refusal()
        );
    }
    fs::remove_file(lab.path("letter/SKILL.md")).unwrap();
    lab.write("letter/skill.md", LETTER);
    assert!(lab.refusal().contains("named exactly SKILL.md"));
}

#[test]
fn a_folder_that_is_too_much_is_refused() {
    let lab = Lab::new();
    for file in 0..500 {
        lab.write(&format!("letter/many/{file}"), "");
    }
    assert!(lab.refusal().contains("more than 500 files and folders"));

    let lab = Lab::new();
    for folder in 0..500 {
        fs::create_dir_all(lab.path(&format!("letter/many/{folder}"))).unwrap();
    }
    assert!(lab.refusal().contains("more than 500 files and folders"));

    let lab = Lab::new();
    lab.write("letter/a/b/c/d/e/f.md", "");
    assert!(lab.read().is_ok());
    lab.write("letter/a/b/c/d/e/f/g.md", "");
    assert!(lab.refusal().contains("nested too deeply"));

    let lab = Lab::new();
    let half = vec![0; 10 * 1024 * 1024];
    lab.write("letter/one.bin", &half);
    lab.write("letter/two.bin", &half);
    assert!(lab.refusal().contains("files are too large"));
}

#[test]
fn a_file_name_that_hides_something_is_refused() {
    let lab = Lab::new();
    lab.write("letter/scripts/a\u{202E}yp.sh", "");
    let refusal = lab.refusal();
    assert!(refusal.contains("not a plain file name"), "{refusal}");
    assert!(!refusal.contains('\u{202E}'), "{refusal}");
}

#[test]
fn a_broken_skill_does_not_hide_the_others() {
    let lab = Lab::new();
    lab.write("alpha/SKILL.md", LETTER.replace("letter\n", "alpha\n"));
    lab.write("broken/readme.md", "");
    lab.write(".cache/readme.md", "");
    lab.write("notes.txt", "");
    let found = find(lab.0.path()).unwrap();
    let names: Vec<_> = found.skills.iter().map(Skill::name).collect();
    assert_eq!(names, ["alpha", "letter"]);
    assert_eq!(found.refused.len(), 1);
    assert_eq!(found.refused[0].0, lab.path("broken"));
    let nothing = find(&lab.path("missing")).unwrap();
    assert!(nothing.skills.is_empty() && nothing.refused.is_empty());
}

#[test]
fn a_folder_with_too_many_skills_is_refused() {
    let lab = Lab::new();
    for skill in 0..200 {
        fs::create_dir(lab.path(&format!("s{skill}"))).unwrap();
    }
    let refusal = find(lab.0.path()).unwrap_err().to_string();
    assert!(refusal.contains("more than 200 skills"), "{refusal}");
}
