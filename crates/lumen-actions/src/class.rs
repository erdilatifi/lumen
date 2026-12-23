#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    ReadInside,
    ReadOutside,
    Undoable,
    Irreversible,
}

impl Class {
    const ALL: [Self; 4] = [
        Self::ReadInside,
        Self::ReadOutside,
        Self::Undoable,
        Self::Irreversible,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadInside => "read_inside",
            Self::ReadOutside => "read_outside",
            Self::Undoable => "undoable",
            Self::Irreversible => "irreversible",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.as_str() == s)
    }

    pub fn join(self, other: Class) -> Class {
        match (self, other) {
            (Class::ReadOutside, Class::Undoable) | (Class::Undoable, Class::ReadOutside) => {
                Class::Irreversible
            }
            _ => self.max(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Class::{self, *};

    #[test]
    fn joining_never_gives_a_looser_class() {
        for a in Class::ALL {
            for b in Class::ALL {
                assert!(a.join(b) >= a && a.join(b) >= b, "{a:?} {b:?}");
                assert_eq!(a.join(b), b.join(a));
            }
        }
    }

    #[test]
    fn a_class_survives_being_written_down() {
        for class in Class::ALL {
            assert_eq!(Class::parse(class.as_str()), Some(class));
        }
        assert_eq!(Class::parse("harmless"), None);
    }

    #[test]
    fn a_change_that_also_reaches_outside_is_irreversible() {
        assert_eq!(ReadOutside.join(Undoable), Irreversible);
    }
}
