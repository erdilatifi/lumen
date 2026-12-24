use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Wry};

use crate::desk::Desk;
use crate::preferences::{
    KEEP_RUNNING, NOTIFY_FAILED, NOTIFY_FINISHED, NOTIFY_STOPPED, Preferences,
};
use crate::system::Offer;

pub const ID: &str = "lumen";
const OPEN: &str = "open";
const QUIT: &str = "quit";
const AT_LOGIN: &str = "at-login";
const UNDER_OPEN_WITH: &str = "under-open-with";

pub fn add(app: &AppHandle, desk: &Desk) -> tauri::Result<()> {
    #[cfg(target_os = "linux")]
    if !crate::tray_host::library_loads() {
        return Err(std::io::Error::other("the AppIndicator library is missing").into());
    } else if !crate::tray_host::images_are_known() {
        return Err(std::io::Error::other("the system does not know image files").into());
    }
    let open = MenuItem::with_id(app, OPEN, "Open Lumen", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "Quit Lumen", true, None::<&str>)?;
    let first = PredefinedMenuItem::separator(app)?;
    let last = PredefinedMenuItem::separator(app)?;
    let offered = Offer::possible().then_some(Offer::is_on as fn(Offer) -> bool);
    let switches = switches(desk.preferences(), offered)
        .into_iter()
        .map(|(id, label, on)| CheckMenuItem::with_id(app, id, label, true, on, None::<&str>))
        .collect::<tauri::Result<Vec<_>>>()?;

    let mut items: Vec<&dyn IsMenuItem<Wry>> = vec![&open, &first];
    items.extend(switches.iter().map(|item| item as &dyn IsMenuItem<Wry>));
    items.push(&last);
    items.push(&quit);
    let menu = Menu::with_items(app, &items)?;

    let desk = desk.clone();
    let mut tray = TrayIconBuilder::with_id(ID)
        .tooltip("Lumen")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| {
            let id = event.id.as_ref();
            match id {
                OPEN => crate::bring_forward(app),
                QUIT => app.exit(0),
                _ => {
                    if let Some(item) = switches.iter().find(|item| item.id() == id) {
                        let on = item.is_checked().unwrap_or(false);
                        let _ = item.set_checked(switch(&desk, id, on));
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::bring_forward(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn is_seen(desk: &Desk) -> bool {
    let desk = desk.clone();
    crate::tray_host::watch(move |seen| desk.tray_seen(seen))
}

#[cfg(not(target_os = "linux"))]
pub fn is_seen(_: &Desk) -> bool {
    true
}

fn switches(
    chosen: Preferences,
    offered: Option<impl Fn(Offer) -> bool>,
) -> Vec<(&'static str, &'static str, bool)> {
    let mut switches = vec![(
        KEEP_RUNNING,
        "Keep running when the window is closed",
        chosen.keep_running,
    )];
    if let Some(is_on) = offered {
        for (id, label) in [
            (AT_LOGIN, "Start with the computer"),
            (UNDER_OPEN_WITH, "Show Lumen under Open with"),
        ] {
            switches.extend(offer(id).map(|offer| (id, label, is_on(offer))));
        }
    }
    switches.extend([
        (
            NOTIFY_FINISHED,
            "Notify when documents are ready",
            chosen.notify_finished,
        ),
        (
            NOTIFY_FAILED,
            "Notify when adding documents fails",
            chosen.notify_failed,
        ),
        (
            NOTIFY_STOPPED,
            "Notify when Lumen stops working",
            chosen.notify_stopped,
        ),
    ]);
    switches
}

fn offer(id: &str) -> Option<Offer> {
    match id {
        AT_LOGIN => Some(Offer::AtLogin),
        UNDER_OPEN_WITH => Some(Offer::UnderOpenWith),
        _ => None,
    }
}

fn switch(desk: &Desk, id: &str, on: bool) -> bool {
    let Some(offer) = offer(id) else {
        return desk.choose(id, on);
    };
    let set = crate::system::program().and_then(|program| offer.set(on, &program));
    if set.is_ok() { on } else { offer.is_on() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flip(chosen: &mut Preferences, name: &str, on: bool) {
        let file = std::env::temp_dir().join(format!("lumen-flip-{}", std::process::id()));
        chosen.choose(name, on, &file).unwrap();
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn each_switch_shows_its_own_choice_and_changes_only_that_one() {
        let all = [true, false].map(|on| {
            switches(
                Preferences {
                    keep_running: on,
                    notify_finished: on,
                    notify_failed: on,
                    notify_stopped: on,
                },
                Some(move |_| on),
            )
        });
        for (list, on) in all.iter().zip([true, false]) {
            assert_eq!(list.len(), 6);
            assert!(list.iter().all(|switch| switch.2 == on));
        }
        for (id, _, was) in switches(Preferences::default(), None::<fn(Offer) -> bool>) {
            let mut chosen = Preferences::default();
            flip(&mut chosen, id, !was);
            for (other, _, on) in switches(chosen, None::<fn(Offer) -> bool>) {
                let before = Preferences::default().is_on(other);
                assert_eq!(on != before, other == id, "{id} {other}");
            }
        }
    }

    #[test]
    fn what_the_system_cannot_do_is_not_offered() {
        let ids = |offered: Option<fn(Offer) -> bool>| {
            switches(Preferences::default(), offered)
                .into_iter()
                .filter(|(id, ..)| offer(id).is_some())
                .count()
        };
        assert_eq!(ids(None), 0);
        assert_eq!(ids(Some(|_| true)), 2);
    }

    #[test]
    fn starting_with_the_computer_and_open_with_are_shown_apart() {
        let shown = switches(
            Preferences::default(),
            Some(|offer| matches!(offer, Offer::AtLogin)),
        );
        let on = |id| shown.iter().any(|switch| switch.0 == id && switch.2);
        assert!(on(AT_LOGIN) && !on(UNDER_OPEN_WITH));
    }
}
