use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Wry};

use crate::desk::Desk;
use crate::preferences::Preferences;
use crate::system::Offer;

pub const ID: &str = "lumen";
const OPEN: &str = "open";
const QUIT: &str = "quit";
const AT_LOGIN: &str = "at-login";
const UNDER_OPEN_WITH: &str = "under-open-with";
const KEEP_RUNNING: &str = "keep-running";
const NOTIFY_FINISHED: &str = "notify-finished";
const NOTIFY_FAILED: &str = "notify-failed";
const NOTIFY_STOPPED: &str = "notify-stopped";

pub fn add(app: &AppHandle, desk: &Desk) -> tauri::Result<()> {
    let chosen = desk.preferences();
    let check = |id: &str, label: &str, on: bool| {
        CheckMenuItem::with_id(app, id, label, true, on, None::<&str>)
    };
    let open = MenuItem::with_id(app, OPEN, "Open Lumen", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "Quit Lumen", true, None::<&str>)?;
    let first = PredefinedMenuItem::separator(app)?;
    let last = PredefinedMenuItem::separator(app)?;
    let mut switches: Vec<CheckMenuItem<Wry>> = vec![check(
        KEEP_RUNNING,
        "Keep running when the window is closed",
        chosen.keep_running,
    )?];
    if Offer::possible() {
        switches.push(check(
            AT_LOGIN,
            "Start with the computer",
            Offer::AtLogin.is_on(),
        )?);
        switches.push(check(
            UNDER_OPEN_WITH,
            "Show Lumen under Open with",
            Offer::UnderOpenWith.is_on(),
        )?);
    }
    switches.push(check(
        NOTIFY_FINISHED,
        "Notify when documents are ready",
        chosen.notify_finished,
    )?);
    switches.push(check(
        NOTIFY_FAILED,
        "Notify when adding documents fails",
        chosen.notify_failed,
    )?);
    switches.push(check(
        NOTIFY_STOPPED,
        "Notify when Lumen stops working",
        chosen.notify_stopped,
    )?);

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

fn switch(desk: &Desk, id: &str, on: bool) -> bool {
    let offer = match id {
        AT_LOGIN => Offer::AtLogin,
        UNDER_OPEN_WITH => Offer::UnderOpenWith,
        _ => {
            desk.change(|preferences| {
                if let Some(choice) = choice(preferences, id) {
                    *choice = on;
                }
            });
            return on;
        }
    };
    let set = std::env::current_exe().and_then(|program| offer.set(on, &program));
    if set.is_ok() { on } else { offer.is_on() }
}

fn choice<'a>(preferences: &'a mut Preferences, id: &str) -> Option<&'a mut bool> {
    match id {
        KEEP_RUNNING => Some(&mut preferences.keep_running),
        NOTIFY_FINISHED => Some(&mut preferences.notify_finished),
        NOTIFY_FAILED => Some(&mut preferences.notify_failed),
        NOTIFY_STOPPED => Some(&mut preferences.notify_stopped),
        _ => None,
    }
}
