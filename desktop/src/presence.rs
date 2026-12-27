use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Hidden,
    Minimised,
}

#[derive(Default)]
pub struct Presence {
    tray_seen: AtomicBool,
    away: AtomicBool,
}

impl Presence {
    pub fn stays(&self, keep_running: bool) -> bool {
        keep_running && self.tray_seen.load(Ordering::SeqCst)
    }

    pub fn put_away(&self) -> Place {
        self.away.store(true, Ordering::SeqCst);
        self.place()
    }

    pub fn came_back(&self) {
        self.away.store(false, Ordering::SeqCst);
    }

    pub fn tray_seen(&self, seen: bool) -> Option<Place> {
        let changed = self.tray_seen.swap(seen, Ordering::SeqCst) != seen;
        (changed && self.away.load(Ordering::SeqCst)).then(|| self.place())
    }

    fn place(&self) -> Place {
        if self.tray_seen.load(Ordering::SeqCst) {
            Place::Hidden
        } else {
            Place::Minimised
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_keeps_lumen_running_only_when_chosen_and_the_tray_icon_is_seen() {
        let presence = Presence::default();
        assert!(!presence.stays(true));
        presence.tray_seen(true);
        assert!(presence.stays(true) && !presence.stays(false));
        presence.tray_seen(false);
        assert!(!presence.stays(true));
    }

    #[test]
    fn a_hidden_window_comes_back_when_the_tray_goes_and_hides_when_it_returns() {
        let presence = Presence::default();
        assert_eq!(presence.put_away(), Place::Minimised);
        assert_eq!(presence.tray_seen(true), Some(Place::Hidden));
        assert_eq!(presence.tray_seen(true), None);
        assert_eq!(presence.put_away(), Place::Hidden);
        assert_eq!(presence.tray_seen(false), Some(Place::Minimised));
        assert_eq!(presence.tray_seen(true), Some(Place::Hidden));
    }

    #[test]
    fn a_window_in_use_is_left_alone_when_the_tray_changes() {
        let presence = Presence::default();
        assert_eq!(presence.tray_seen(true), None);
        presence.put_away();
        presence.came_back();
        assert_eq!(presence.tray_seen(false), None);
        assert_eq!(presence.tray_seen(true), None);
    }
}
