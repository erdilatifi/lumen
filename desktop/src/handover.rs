use std::time::{Duration, Instant};

use tauri::{Url, WebviewWindow};

use crate::logs::Logs;
use crate::session::Session;

const FIRST_PAUSE: Duration = Duration::from_millis(250);
const LONGEST_PAUSE: Duration = Duration::from_secs(5);
const LIMIT: Duration = Duration::from_secs(120);

pub fn start(window: WebviewWindow, session: Session, logs: Logs, url: Url, loaded: bool) {
    let Some(page) = session.expect_secret(&url) else {
        return;
    };
    std::thread::spawn(move || {
        if !loaded {
            std::thread::sleep(FIRST_PAUSE);
        }
        let given = offer(&session, page, &url, LIMIT, |script| {
            let session = session.clone();
            let _ = window.eval_with_callback(script, move |answer| {
                if answer == "true" {
                    session.secret_taken(page);
                }
            });
        });
        if !given {
            logs.note("the page did not get the start secret");
        }
    });
}

fn offer(session: &Session, page: u64, url: &Url, limit: Duration, give: impl Fn(String)) -> bool {
    let started = Instant::now();
    let mut pause = FIRST_PAUSE;
    while session.awaits_secret(page) {
        if started.elapsed() >= limit {
            return false;
        }
        if let Some(script) = session.hand_over(url.as_str()) {
            give(script);
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(LONGEST_PAUSE);
    }
    true
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::session::Secret;

    fn serving() -> (Session, Url) {
        let session = Session::default();
        session.open("127.0.0.1:7700".parse().unwrap(), Secret::new().unwrap());
        (
            session,
            Url::parse("http://127.0.0.1:7700/settings").unwrap(),
        )
    }

    #[test]
    fn a_lost_secret_is_offered_again_until_the_page_took_it() {
        let (session, url) = serving();
        let page = session.expect_secret(&url).unwrap();
        let offers = Cell::new(0);
        assert!(offer(&session, page, &url, LIMIT, |_| {
            offers.set(offers.get() + 1);
            if offers.get() == 3 {
                session.secret_taken(page);
            }
        }));
        assert_eq!(offers.get(), 3);
    }

    #[test]
    fn a_page_that_was_left_is_offered_nothing_and_a_silent_one_not_forever() {
        let (session, url) = serving();
        let left = session.expect_secret(&url).unwrap();
        let shown = session.expect_secret(&url).unwrap();
        session.secret_taken(left);
        assert!(!session.awaits_secret(left) && session.awaits_secret(shown));
        assert!(offer(&session, left, &url, LIMIT, |_| panic!("offered")));
        assert!(!offer(&session, shown, &url, FIRST_PAUSE, |_| ()));

        let local = Url::parse("tauri://localhost/index.html").unwrap();
        assert_eq!(session.expect_secret(&local), None);
        assert!(!session.awaits_secret(shown));
    }
}
