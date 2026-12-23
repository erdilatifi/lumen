use std::time::Duration;

const LIMIT: u32 = 3;
const STABLE: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Restarts {
    used: u32,
}

impl Restarts {
    pub fn allow(&mut self, ran: Duration) -> bool {
        if ran >= STABLE {
            self.used = 0;
        }
        if self.used == LIMIT {
            return false;
        }
        self.used += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_keeps_crashing_is_restarted_three_times() {
        let mut restarts = Restarts::default();
        let allowed = [0; 5].map(|_| restarts.allow(Duration::from_secs(1)));
        assert_eq!(allowed, [true, true, true, false, false]);
    }

    #[test]
    fn a_server_that_ran_for_a_minute_gets_three_new_tries() {
        let mut restarts = Restarts::default();
        for _ in 0..3 {
            assert!(restarts.allow(Duration::ZERO));
        }
        assert!(restarts.allow(STABLE));
        assert!(restarts.allow(Duration::ZERO));
        assert!(restarts.allow(Duration::ZERO));
        assert!(!restarts.allow(Duration::ZERO));
    }
}
