#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    ReadInside,
    ReadOutside,
    Undoable,
    Irreversible,
}

impl Class {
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

    const ALL: [Class; 4] = [ReadInside, ReadOutside, Undoable, Irreversible];

    #[test]
    fn joining_never_gives_a_looser_class() {
        for a in ALL {
            for b in ALL {
                assert!(a.join(b) >= a && a.join(b) >= b, "{a:?} {b:?}");
                assert_eq!(a.join(b), b.join(a));
            }
        }
    }

    #[test]
    fn a_change_that_also_reaches_outside_is_irreversible() {
        assert_eq!(ReadOutside.join(Undoable), Irreversible);
    }
}
