use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use crate::guard::{self, Trial};
use crate::logs::Logs;
use crate::rollback::{Rollback, State, Step};
use crate::server::{self, Folders};
use crate::session::Session;
use crate::supervisor::Supervisor;
use crate::update;

pub const GO_BACK: &str = if cfg!(windows) {
    "http://tauri.localhost/go-back"
} else {
    "tauri://localhost/go-back"
};
const TRY_AGAIN: &str = "Try again";
const FIRST_LOOK: Duration = Duration::from_millis(100);
const BETWEEN_TRIES: Duration = Duration::from_secs(5);
const HEALTH_LIMIT: Duration = Duration::from_secs(if cfg!(debug_assertions) { 30 } else { 180 });

pub fn follow(app: &AppHandle, trial: Trial, session: Session, logs: Logs) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut serving = None::<Instant>;
        while trial.undecided() {
            if let Some(api) = session.api() {
                let since = serving.get_or_insert_with(Instant::now).elapsed();
                if session.page_works() && api.answers().is_ok() {
                    match trial.passed() {
                        Ok(()) => logs.note("the new version works"),
                        Err(error) => {
                            logs.note(&format!("the result was not saved: {error}"));
                            std::thread::sleep(BETWEEN_TRIES);
                        }
                    }
                } else if since > HEALTH_LIMIT && trial.failed() {
                    logs.note("the new version did not answer");
                    app.exit(1);
                }
            }
            std::thread::sleep(FIRST_LOOK);
        }
    });
}

pub fn script(data: &Path) -> Option<String> {
    let state = Rollback::new(data).ok()?.state()?;
    offered(&state)
}

fn offered(state: &State) -> Option<String> {
    matches!(state.step, Step::Kept | Step::Trying).then(|| {
        let earlier = json!({ "version": state.from, "saved": state.saved, "goBack": GO_BACK });
        format!("window.lumenEarlierVersion = {earlier};")
    })
}

pub fn tell(app: &AppHandle, folders: &Folders, state: &State) {
    let Ok(back) = Rollback::new(&folders.data) else {
        return;
    };
    let _ = if state.asked {
        update::later(folders)
    } else {
        update::skip(folders, &state.to)
    };
    let words = returned(state, &back.newer_data());
    app.dialog()
        .message(words)
        .title("Lumen")
        .show(move |_| drop(back.forget()));
}

fn returned(state: &State, newer: &Path) -> String {
    let State { from, to, .. } = state;
    let newer = newer.display();
    if state.asked {
        format!(
            "Lumen {from} is back, with your data as it was before the update.\n\n\
             What you did in Lumen {to} is also kept in this folder until the next update:\n\n{newer}"
        )
    } else {
        format!(
            "Lumen {to} did not work on this computer. Lumen {from} is back, with your data as it \
             was before the update."
        )
    }
}

pub fn stuck(app: &AppHandle, data: PathBuf, problem: &str) {
    let folder = Rollback::new(&data).map_or_else(
        |_| data.display().to_string(),
        |back| back.folder().display().to_string(),
    );
    let words = format!(
        "Lumen could not finish an update or going back from it: {problem}\n\n\
         Nothing was deleted. The copy from before the update is in this folder:\n\n{folder}"
    );
    let after = app.clone();
    app.dialog()
        .message(words)
        .title("Lumen")
        .buttons(MessageDialogButtons::OkCancelCustom(
            TRY_AGAIN.into(),
            "Close".into(),
        ))
        .show(move |again| {
            if again {
                let _ = guard::try_again(&data);
            }
            after.exit(0);
        });
}

pub fn ask(app: &AppHandle, folders: &Folders) {
    let (app, folders) = (app.clone(), folders.clone());
    std::thread::spawn(move || {
        if let Some(_busy) = update::begin()
            && let Err(error) = go_back(&app, &folders)
        {
            update::tell(&app, &format!("{error}\n\nThis version keeps working."));
        }
    });
}

fn go_back(app: &AppHandle, folders: &Folders) -> Result<(), String> {
    let back = Rollback::new(&folders.data).map_err(|error| error.to_string())?;
    let Some(state) = back.state().filter(|state| state.step == Step::Kept) else {
        return Err("There is no earlier version to go back to.".to_string());
    };
    if !confirmed(app, &explained(&state), "Choose a folder") {
        return Ok(());
    }
    let Some(chosen) = app.dialog().file().blocking_pick_folder() else {
        return Ok(());
    };
    let chosen = chosen.into_path().map_err(|error| error.to_string())?;
    let saved = free_name(&chosen, &state.to);
    app.state::<Supervisor>().stop();
    update::show(app, "saving");
    let last = match export(folders, &saved) {
        Ok(()) => last_question(&state, &saved),
        Err(error) => without_export(&state, &error, &back.newer_data()),
    };
    let ready = (|| -> Result<bool, String> {
        if !confirmed(app, &last, "Go back") {
            return Ok(false);
        }
        back.change(|state| {
            state.asked = true;
            state.step = Step::Returning;
        })
        .map_err(|error| error.to_string())?;
        guard::spawn(&back)
            .inspect_err(|_| {
                let _ = back.step(Step::Kept);
            })
            .map_err(|error| error.to_string())?;
        Ok(true)
    })();
    match ready {
        Ok(true) => app.exit(0),
        Ok(false) => crate::open_again(app),
        Err(error) => {
            update::tell(app, &format!("{error}\n\nThis version keeps working."));
            crate::open_again(app);
        }
    }
    Ok(())
}

fn explained(state: &State) -> String {
    let State { from, to, .. } = state;
    format!(
        "Lumen {from} can come back, with your data as it was before the update to {to}.\n\n\
         What you did since the update is not in that copy. Lumen therefore first saves everything \
         as it is now in a folder you choose. Nothing changes before you agree once more."
    )
}

fn last_question(state: &State, saved: &Path) -> String {
    format!(
        "Everything is saved in this folder:\n\n{}\n\nKeep it private: it holds your documents and \
         the keys of this Lumen.\n\nGo back to Lumen {} now? What you did since the update will \
         not be in it.",
        saved.display(),
        state.from
    )
}

fn without_export(state: &State, error: &str, newer: &Path) -> String {
    format!(
        "Lumen could not save everything in the folder you chose: {error}\n\nYou can still go \
         back. Your data as it is now then stays in this folder until the next update:\n\n{}\n\n\
         Go back to Lumen {} now? What you did since the update will not be in it.",
        newer.display(),
        state.from
    )
}

fn free_name(folder: &Path, version: &str) -> PathBuf {
    let mut free = folder.join(format!("lumen-{version}"));
    let mut number = 2;
    while free.exists() {
        free = folder.join(format!("lumen-{version}-{number}"));
        number += 1;
    }
    free
}

fn export(folders: &Folders, into: &Path) -> Result<(), String> {
    let output = server::lumen(folders)
        .and_then(|mut command| command.arg("backup").arg(into).output())
        .map_err(|error| error.to_string())?;
    if output.status.success() && into.join("lumen.db").is_file() {
        Ok(())
    } else {
        Err(update::reason(&String::from_utf8_lossy(&output.stderr)))
    }
}

fn confirmed(app: &AppHandle, words: &str, yes: &str) -> bool {
    app.dialog()
        .message(words)
        .title("Lumen")
        .buttons(MessageDialogButtons::OkCancelCustom(
            yes.into(),
            "Not now".into(),
        ))
        .blocking_show()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rollback::Kind;

    fn state(step: Step) -> State {
        State {
            step,
            saved: 7,
            ..State::new("1.0.0\"", "2.0.0", Kind::Appimage, Path::new("p"))
        }
    }

    #[test]
    fn going_back_is_offered_only_while_there_is_a_copy() {
        for step in [
            Step::Prepared,
            Step::Paused,
            Step::Returning,
            Step::Returned,
        ] {
            assert_eq!(offered(&state(step)), None);
        }
        let script = offered(&state(Step::Kept)).unwrap();
        let given = script
            .strip_prefix("window.lumenEarlierVersion = ")
            .and_then(|script| script.strip_suffix(';'))
            .unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(given).unwrap(),
            json!({ "version": "1.0.0\"", "saved": 7, "goBack": GO_BACK })
        );
    }

    #[test]
    fn an_export_never_goes_into_a_folder_that_exists() {
        let folder = std::env::temp_dir().join(format!("lumen-export-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("lumen-2.0.0")).unwrap();
        assert_eq!(free_name(&folder, "2.0.0"), folder.join("lumen-2.0.0-2"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn both_questions_say_that_later_work_is_not_in_the_copy() {
        let state = state(Step::Kept);
        assert!(explained(&state).contains("What you did since the update is not in that copy"));
        let last = last_question(&state, Path::new("saved-here"));
        assert!(last.contains("saved-here") && last.contains("will not be in it"));
    }
}
