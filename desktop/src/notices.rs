use std::collections::HashMap;

use crate::preferences::Preferences;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Finished,
    Failed,
    Stopped,
    NotAdded,
}

impl Notice {
    pub fn words(self) -> &'static str {
        match self {
            Self::Finished => "Your documents are ready.",
            Self::Failed => "Adding documents failed. Open Lumen to see why.",
            Self::Stopped => "Lumen stopped working. Open it to see what happened.",
            Self::NotAdded => "That file could not be added to Lumen.",
        }
    }

    pub fn wanted(self, watching: bool, preferences: Preferences) -> bool {
        if watching && self != Self::NotAdded {
            return false;
        }
        match self {
            Self::Finished => preferences.notify_finished,
            Self::Failed | Self::NotAdded => preferences.notify_failed,
            Self::Stopped => preferences.notify_stopped,
        }
    }
}

#[derive(Default)]
pub struct Jobs {
    seen: Option<HashMap<String, String>>,
}

impl Jobs {
    pub fn running(&self) -> bool {
        self.seen
            .iter()
            .flat_map(HashMap::values)
            .any(|status| ended(status).is_none())
    }

    pub fn news(&mut self, jobs: Vec<(String, String)>) -> Vec<Notice> {
        let mut news = Vec::new();
        if let Some(before) = &self.seen {
            for (id, status) in &jobs {
                let Some(notice) = ended(status) else {
                    continue;
                };
                if before.get(id) != Some(status) && !news.contains(&notice) {
                    news.push(notice);
                }
            }
        }
        self.seen = Some(jobs.into_iter().collect());
        news
    }
}

fn ended(status: &str) -> Option<Notice> {
    match status {
        "succeeded" => Some(Notice::Finished),
        "failed" | "interrupted" => Some(Notice::Failed),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jobs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(id, status)| (id.to_string(), status.to_string()))
            .collect()
    }

    #[test]
    fn only_a_job_that_ends_while_watched_is_news_and_only_once() {
        let mut watched = Jobs::default();
        let old = [("a", "succeeded"), ("b", "failed"), ("c", "running")];
        assert_eq!(watched.news(jobs(&old)), []);
        assert_eq!(watched.news(jobs(&old)), []);
        assert_eq!(
            watched.news(jobs(&[("c", "succeeded"), ("d", "queued")])),
            [Notice::Finished]
        );
        assert_eq!(
            watched.news(jobs(&[
                ("c", "succeeded"),
                ("d", "failed"),
                ("e", "failed")
            ])),
            [Notice::Failed]
        );
        assert_eq!(watched.news(jobs(&[("f", "running")])), []);
        assert_eq!(
            watched.news(jobs(&[("f", "interrupted")])),
            [Notice::Failed]
        );
    }

    #[test]
    fn only_a_job_that_has_not_ended_counts_as_running() {
        let mut watched = Jobs::default();
        assert!(!watched.running());
        for (status, running) in [
            ("queued", true),
            ("running", true),
            ("succeeded", false),
            ("failed", false),
            ("interrupted", false),
        ] {
            watched.news(jobs(&[("a", status)]));
            assert_eq!(watched.running(), running, "{status}");
        }
    }

    #[test]
    fn a_focused_window_already_shows_it_except_a_file_that_was_not_added() {
        let chosen = Preferences::default();
        for notice in [Notice::Finished, Notice::Failed, Notice::Stopped] {
            assert!(notice.wanted(false, chosen) && !notice.wanted(true, chosen));
        }
        assert!(Notice::NotAdded.wanted(true, chosen));
    }

    #[test]
    fn each_kind_can_be_switched_off_on_its_own() {
        let kinds = [Notice::Finished, Notice::Failed, Notice::Stopped];
        for off in 0..3 {
            let preferences = Preferences {
                notify_finished: off != 0,
                notify_failed: off != 1,
                notify_stopped: off != 2,
                ..Preferences::default()
            };
            for (at, kind) in kinds.into_iter().enumerate() {
                assert_eq!(kind.wanted(false, preferences), at != off);
            }
        }
    }
}
