use crate::class::Class;
use crate::target::Target;
use blake3::{Hash, Hasher};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fingerprint(Hash);

impl Fingerprint {
    pub fn from_hex(text: &str) -> Option<Self> {
        Hash::from_hex(text).ok().map(Self)
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    name: String,
    class: Option<Class>,
    claim: Class,
}

impl Tool {
    pub fn classified(name: impl Into<String>, class: Class) -> Self {
        Self {
            name: name.into(),
            class: Some(class),
            claim: Class::ReadInside,
        }
    }

    pub fn unclassified(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            class: None,
            claim: Class::ReadInside,
        }
    }

    pub fn with_maker_claim(mut self, claim: Class) -> Self {
        self.claim = self.claim.join(claim);
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn is_classified(&self) -> bool {
        self.class.is_some()
    }

    fn class(&self) -> Class {
        self.class.unwrap_or(Class::Irreversible).join(self.claim)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    tool: Tool,
    target: Target,
    content: Vec<u8>,
}

impl Action {
    pub fn new(tool: Tool, target: Target, content: impl Into<Vec<u8>>) -> Self {
        Self {
            tool,
            target,
            content: content.into(),
        }
    }

    pub fn tool(&self) -> &Tool {
        &self.tool
    }

    pub fn target(&self) -> &Target {
        &self.target
    }

    pub fn content(&self) -> &[u8] {
        &self.content
    }

    pub fn class(&self) -> Class {
        self.tool.class().join(self.target.least_class())
    }

    pub fn fingerprint(&self) -> Fingerprint {
        let (kind, first, second) = match &self.target {
            Target::Project(path) => (0, path.as_str(), ""),
            Target::ProjectMove { from, to } => (1, from.as_str(), to.as_str()),
            Target::Web(address) => (2, address.as_str(), ""),
            Target::OutsideFile(path) => (3, path.as_str(), ""),
            Target::Service { name, address } => (4, name.as_str(), address.as_str()),
            Target::ProjectItem { kind, id } => (5, kind.as_str(), id.as_str()),
        };
        let mut hasher = Hasher::new_derive_key("lumen-actions 2026-12-23 action v1");
        hasher.update(&[kind]);
        for field in [
            self.tool.name.as_bytes(),
            first.as_bytes(),
            second.as_bytes(),
            &self.content,
        ] {
            hasher.update(&(field.len() as u64).to_le_bytes());
            hasher.update(field);
        }
        Fingerprint(hasher.finalize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::ProjectPath;

    fn action(tool: &str, target: Target, content: &str) -> Action {
        Action::new(Tool::unclassified(tool), target, content)
    }

    fn path(path: &str) -> ProjectPath {
        ProjectPath::new(path).unwrap()
    }

    fn service(name: &str, address: &str) -> Target {
        Target::Service {
            name: name.into(),
            address: address.into(),
        }
    }

    #[test]
    fn moving_a_letter_between_fields_changes_the_fingerprint() {
        let moved = |from: &str, to: &str| Target::ProjectMove {
            from: path(from),
            to: path(to),
        };
        for (a, b) in [
            (
                action("ab", service("c", "d"), "e"),
                action("a", service("bc", "d"), "e"),
            ),
            (
                action("a", service("bc", "d"), "e"),
                action("a", service("b", "cd"), "e"),
            ),
            (
                action("a", service("b", "cd"), "e"),
                action("a", service("b", "c"), "de"),
            ),
            (
                action("a", moved("bc", "d"), ""),
                action("a", moved("b", "cd"), ""),
            ),
        ] {
            assert_ne!(a.fingerprint(), b.fingerprint(), "{a:?} {b:?}");
        }
    }

    #[test]
    fn the_same_text_as_another_kind_of_target_changes_the_fingerprint() {
        let inside = action("a", Target::Project(path("b")), "c");
        let outside = action("a", Target::OutsideFile("b".into()), "c");
        assert_ne!(inside.fingerprint(), outside.fingerprint());
        let item = Target::ProjectItem {
            kind: "b".into(),
            id: "c".into(),
        };
        let service = action("a", service("b", "c"), "d");
        assert_ne!(action("a", item, "d").fingerprint(), service.fingerprint());
    }

    #[test]
    fn a_fingerprint_survives_being_written_down() {
        let print = action("a", Target::Project(path("b")), "c").fingerprint();
        assert_eq!(Fingerprint::from_hex(&print.to_string()), Some(print));
        assert_eq!(Fingerprint::from_hex("not a fingerprint"), None);
    }
}
