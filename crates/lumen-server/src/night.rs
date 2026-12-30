use std::sync::atomic::Ordering;

use lumen_store::LearnEvent;

use crate::background::Machine;
use crate::config::ConsolidationConfig;
use crate::engine::Engine;

const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;
const BETWEEN_NIGHTS_MS: i64 = 16 * HOUR_MS;
const RETRY_WINDOW_MS: i64 = 6 * HOUR_MS;
const PAUSE_AFTER_STOP_MS: i64 = HOUR_MS;
const CATCH_UP_QUIET_MS: i64 = 15 * MINUTE_MS;
const CATCH_UP_INPUT_MS: u64 = 10 * MINUTE_MS as u64;
const SLEPT_MS: i64 = 5 * MINUTE_MS;

pub const STOPPED: &str = "stopped";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct History {
    pub complete: Option<i64>,
    pub stopped: Option<i64>,
}

impl History {
    pub fn of<'a>(runs_newest_first: impl IntoIterator<Item = &'a LearnEvent>) -> Self {
        let mut history = Self::default();
        for (age, run) in runs_newest_first.into_iter().enumerate() {
            if !was_stopped(run) {
                history.complete = Some(run.created_at);
                break;
            }
            if age == 0 {
                history.stopped = Some(run.created_at);
            }
        }
        history
    }

    fn rested(&self, now: i64) -> bool {
        self.stopped
            .is_none_or(|t| now.saturating_sub(t) >= PAUSE_AFTER_STOP_MS)
    }

    fn complete_within(&self, now: i64, span: i64) -> bool {
        self.complete.is_some_and(|t| now.saturating_sub(t) < span)
    }
}

fn was_stopped(run: &LearnEvent) -> bool {
    run.detail["steps"]
        .as_array()
        .is_some_and(|steps| steps.iter().any(|s| s["status"] == STOPPED))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occasion {
    Night,
    CatchUp,
}

#[derive(Debug, Clone, Copy)]
pub struct Quiet {
    pub started: i64,
    pub last_request: i64,
    pub input_idle_ms: Option<u64>,
}

pub fn occasion(
    now: i64,
    history: History,
    config: &ConsolidationConfig,
    quiet: Quiet,
) -> Option<Occasion> {
    if !history.rested(now) {
        return None;
    }
    let idle_ms = i64::try_from(config.idle_seconds)
        .unwrap_or(i64::MAX)
        .saturating_mul(1000);
    let since_set_hour = (now - i64::from(config.hour_utc) * HOUR_MS).rem_euclid(DAY_MS);
    let stopped_tonight = history.stopped.is_some_and(|t| t >= now - since_set_hour);
    if (since_set_hour < HOUR_MS || stopped_tonight && since_set_hour < RETRY_WINDOW_MS)
        && !history.complete_within(now, BETWEEN_NIGHTS_MS)
        && now.saturating_sub(quiet.last_request) >= idle_ms
    {
        return Some(Occasion::Night);
    }
    let unused_since = quiet.last_request.max(quiet.started);
    (config.catch_up
        && !history.complete_within(now, DAY_MS)
        && now.saturating_sub(unused_since) >= CATCH_UP_QUIET_MS
        && quiet
            .input_idle_ms
            .is_none_or(|idle| idle >= CATCH_UP_INPUT_MS))
    .then_some(Occasion::CatchUp)
}

pub struct Watch<'a> {
    engine: &'a Engine,
    machine: &'a dyn Machine,
    occasion: Occasion,
    began: i64,
    began_awake_ms: Option<u64>,
}

impl<'a> Watch<'a> {
    pub fn new(
        engine: &'a Engine,
        machine: &'a dyn Machine,
        occasion: Occasion,
        began: i64,
    ) -> Self {
        Self {
            engine,
            machine,
            occasion,
            began,
            began_awake_ms: machine.awake_ms(),
        }
    }

    pub fn reason_to_stop(&self, now: i64) -> Option<&'static str> {
        let least_free = self.engine.config.consolidation.min_free_mb;
        if self.engine.background.stopped() {
            Some("the server stops")
        } else if self.engine.background_paused() {
            Some("paused")
        } else if self.engine.user_waits()
            || self.engine.last_request.load(Ordering::Relaxed) > self.began
        {
            Some("a request arrived")
        } else if self.engine.store.task_running(now).unwrap_or(true) {
            Some("a task is running")
        } else if self.input_returned(now) {
            Some("the keyboard or mouse is in use")
        } else if self.machine.on_battery() {
            Some("the computer runs on battery")
        } else if self.machine.free_mb().is_some_and(|free| free < least_free) {
            Some("too little free memory")
        } else if self.slept(now) {
            Some("the computer slept")
        } else {
            None
        }
    }

    fn input_returned(&self, now: i64) -> bool {
        self.occasion == Occasion::CatchUp
            && self.machine.input_idle_ms().is_some_and(|idle| {
                i64::try_from(idle).unwrap_or(i64::MAX) < now.saturating_sub(self.began)
            })
    }

    fn slept(&self, now: i64) -> bool {
        let (Some(before), Some(after)) = (self.began_awake_ms, self.machine.awake_ms()) else {
            return false;
        };
        let awake = i64::try_from(after.saturating_sub(before)).unwrap_or(i64::MAX);
        now.saturating_sub(self.began).saturating_sub(awake) > SLEPT_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run(created_at: i64, status: &str) -> LearnEvent {
        LearnEvent {
            id: created_at.to_string(),
            scope: "deployment".into(),
            kind: "consolidation".into(),
            detail: json!({ "steps": [{ "name": "labels", "status": status }] }),
            created_at,
        }
    }

    fn at(day: i64, hour: i64) -> i64 {
        day * DAY_MS + hour * HOUR_MS
    }

    fn unused() -> Quiet {
        Quiet {
            started: 0,
            last_request: 0,
            input_idle_ms: None,
        }
    }

    fn with_catch_up() -> ConsolidationConfig {
        ConsolidationConfig {
            catch_up: true,
            ..ConsolidationConfig::default()
        }
    }

    #[test]
    fn a_stopped_run_is_not_the_last_complete_run() {
        let runs = [run(30, STOPPED), run(20, "done"), run(10, "done")];
        assert_eq!(
            History::of(&runs),
            History {
                complete: Some(20),
                stopped: Some(30)
            }
        );
        let finished = [run(30, "done"), run(20, STOPPED)];
        assert_eq!(
            History::of(&finished),
            History {
                complete: Some(30),
                stopped: None
            }
        );
    }

    #[test]
    fn the_nightly_run_is_due_once_in_its_hour() {
        let config = ConsolidationConfig::default();
        let done = |t| History {
            complete: Some(t),
            stopped: None,
        };
        let due = |now, history| occasion(now, history, &config, unused());
        assert_eq!(due(at(3, 2), History::default()), Some(Occasion::Night));
        assert_eq!(due(at(3, 3), History::default()), None);
        assert_eq!(due(at(3, 2) + MINUTE_MS, done(at(3, 2))), None);
        assert_eq!(due(at(4, 2), done(at(3, 2))), Some(Occasion::Night));
    }

    #[test]
    fn a_stopped_run_is_not_tried_again_within_the_hour() {
        let history = History {
            complete: None,
            stopped: Some(at(3, 2)),
        };
        for config in [ConsolidationConfig::default(), with_catch_up()] {
            assert_eq!(
                occasion(at(3, 2) + 59 * MINUTE_MS, history, &config, unused()),
                None
            );
        }
        assert_eq!(
            occasion(at(3, 12), history, &with_catch_up(), unused()),
            Some(Occasion::CatchUp)
        );
    }

    #[test]
    fn a_stopped_night_is_tried_again_for_six_hours() {
        let config = ConsolidationConfig::default();
        let stopped = History {
            complete: None,
            stopped: Some(at(3, 2) + 10 * MINUTE_MS),
        };
        let due = |now, history| occasion(now, history, &config, unused());
        let retry = at(3, 3) + 10 * MINUTE_MS;
        assert_eq!(due(retry, stopped), Some(Occasion::Night));
        assert_eq!(due(at(3, 8) - MINUTE_MS, stopped), Some(Occasion::Night));
        assert_eq!(due(at(3, 8), stopped), None);
        assert_eq!(due(at(3, 9), stopped), None);
        assert_eq!(due(at(4, 3), stopped), None);
        let finished = History {
            complete: Some(retry),
            stopped: None,
        };
        assert_eq!(due(at(3, 5), finished), None);
        assert_eq!(due(at(4, 2), finished), Some(Occasion::Night));
        let busy = Quiet {
            last_request: retry - MINUTE_MS,
            ..unused()
        };
        assert_eq!(occasion(retry, stopped, &config, busy), None);
    }

    #[test]
    fn a_run_finished_late_in_the_retry_window_does_not_cost_the_next_night() {
        let config = ConsolidationConfig::default();
        let late = History {
            complete: Some(at(3, 8)),
            stopped: None,
        };
        assert_eq!(
            occasion(at(4, 2), late, &config, unused()),
            Some(Occasion::Night)
        );
    }

    #[test]
    fn catching_up_is_off_unless_it_is_turned_on() {
        let noon = at(3, 12);
        let config = ConsolidationConfig::default();
        assert_eq!(occasion(noon, History::default(), &config, unused()), None);
        assert_eq!(
            occasion(noon, History::default(), &with_catch_up(), unused()),
            Some(Occasion::CatchUp)
        );
    }

    #[test]
    fn catching_up_waits_for_a_day_without_a_run_and_a_free_computer() {
        let noon = at(3, 12);
        let due = |history, quiet| occasion(noon, history, &with_catch_up(), quiet);
        let recent = History {
            complete: Some(noon - DAY_MS + MINUTE_MS),
            stopped: None,
        };
        assert_eq!(due(recent, unused()), None);
        let just_started = Quiet {
            started: noon - 14 * MINUTE_MS,
            ..unused()
        };
        assert_eq!(due(History::default(), just_started), None);
        let just_asked = Quiet {
            last_request: noon - 14 * MINUTE_MS,
            ..unused()
        };
        assert_eq!(due(History::default(), just_asked), None);
        let typing = Quiet {
            input_idle_ms: Some(CATCH_UP_INPUT_MS - 1),
            ..unused()
        };
        assert_eq!(due(History::default(), typing), None);
        let away = Quiet {
            input_idle_ms: Some(CATCH_UP_INPUT_MS),
            ..unused()
        };
        assert_eq!(due(History::default(), away), Some(Occasion::CatchUp));
    }
}
