use serde::Deserialize;

use crate::Refusal;
use crate::folder::hides;

const NAME: usize = 64;
const DESCRIPTION: usize = 1024;
const COMPATIBILITY: usize = 500;
const LICENSE: usize = 500;
const HEAD_BYTES: usize = 16 * 1024;
const FENCE: &str = "---";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Head {
    pub name: String,
    pub description: String,
    pub license: Option<String>,
    pub compatibility: Option<String>,
    pub allowed_tools: Option<Wishes>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Wishes {
    Line(String),
    List(Vec<String>),
}

impl Wishes {
    pub fn line(self) -> String {
        match self {
            Self::Line(line) => line,
            Self::List(list) => list.join(" "),
        }
    }
}

pub fn split(text: &str, folder: &str) -> Result<(Head, String), Refusal> {
    let (head, body) = fenced(text).ok_or_else(|| {
        Refusal::new("SKILL.md does not start with a description between two lines of ---")
    })?;
    if head.len() > HEAD_BYTES {
        return Err(Refusal::new(
            "the description part of SKILL.md is too large",
        ));
    }
    let head: Head = serde_yaml_ng::from_str(head).map_err(|e| {
        Refusal::new(format!(
            "the description part of SKILL.md cannot be read: {e}"
        ))
    })?;
    head.check(folder)?;
    let body = body.trim();
    if body.is_empty() {
        return Err(Refusal::new("SKILL.md has no instructions"));
    }
    Ok((head, body.to_owned()))
}

impl Head {
    fn check(&self, folder: &str) -> Result<(), Refusal> {
        if !is_name(&self.name) {
            return Err(Refusal::new(
                "its name may have only a-z, 0-9 and single hyphens between them, at most 64",
            ));
        }
        if self.name != folder {
            return Err(Refusal::new(format!(
                "it is named {:?} but its folder is named {folder:?}",
                self.name
            )));
        }
        let wishes = self.allowed_tools.clone().map(Wishes::line);
        let fields = [
            ("description", Some(&self.description), DESCRIPTION),
            ("compatibility", self.compatibility.as_ref(), COMPATIBILITY),
            ("license", self.license.as_ref(), LICENSE),
            ("allowed-tools", wishes.as_ref(), HEAD_BYTES),
        ];
        for (field, value, limit) in fields {
            let Some(value) = value else { continue };
            if value.trim().is_empty() {
                return Err(Refusal::new(format!("its {field} is empty")));
            }
            if value.chars().count() > limit {
                return Err(Refusal::new(format!("its {field} is too long")));
            }
            if value.chars().any(hides) {
                return Err(Refusal::new(format!("its {field} has hidden characters")));
            }
        }
        Ok(())
    }
}

fn fenced(text: &str) -> Option<(&str, &str)> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next().filter(|line| line.trim_end() == FENCE)?;
    let start = first.len();
    let mut end = start;
    for line in lines {
        if line.trim_end() == FENCE {
            return Some((&text[start..end], &text[end + line.len()..]));
        }
        end += line.len();
    }
    None
}

fn is_name(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    name.len() <= NAME
        && name
            .split('-')
            .all(|part| !part.is_empty() && part.chars().all(plain))
}
