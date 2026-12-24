use std::rc::Rc;

use gio::prelude::*;
use gio::{BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags, glib};

const LIBRARIES: [&str; 4] = [
    "libayatana-appindicator3.so.1",
    "libappindicator3.so.1",
    "libayatana-appindicator3.so",
    "libappindicator3.so",
];
const ICON: &[u8] = include_bytes!("../icons/icon.png");
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const BUS: &str = "org.freedesktop.DBus";
const LIMIT_MS: i32 = 1000;

pub fn library_loads() -> bool {
    any_loads(&LIBRARIES)
}

pub fn images_are_known() -> bool {
    gio::content_type_guess(None::<&std::path::Path>, ICON).0 == "image/png"
}

fn any_loads(names: &[&str]) -> bool {
    names
        .iter()
        .any(|name| match unsafe { libloading::Library::new(*name) } {
            Ok(library) => {
                std::mem::forget(library);
                true
            }
            Err(_) => false,
        })
}

pub fn watch(changed: impl Fn(bool) + 'static) -> bool {
    let Ok(bus) = gio::bus_get_sync(BusType::Session, None::<&Cancellable>) else {
        return false;
    };
    let changed = Rc::new(changed);
    for (sender, interface, member, about) in [
        (WATCHER, WATCHER, "StatusNotifierHostRegistered", None),
        (WATCHER, WATCHER, "StatusNotifierHostUnregistered", None),
        (WATCHER, PROPERTIES, "PropertiesChanged", None),
        (BUS, BUS, "NameOwnerChanged", Some(WATCHER)),
    ] {
        let changed = changed.clone();
        std::mem::forget(bus.subscribe_to_signal(
            Some(sender),
            Some(interface),
            Some(member),
            None,
            about,
            DBusSignalFlags::NONE,
            move |signal| {
                let changed = changed.clone();
                ask_again(signal.connection, move |seen| changed(seen));
            },
        ));
    }
    has_host(bus.call_sync(
        Some(WATCHER),
        WATCHER_PATH,
        PROPERTIES,
        "Get",
        Some(&question()),
        None,
        DBusCallFlags::NO_AUTO_START,
        LIMIT_MS,
        None::<&Cancellable>,
    ))
}

fn ask_again(bus: &DBusConnection, answered: impl FnOnce(bool) + 'static) {
    bus.call(
        Some(WATCHER),
        WATCHER_PATH,
        PROPERTIES,
        "Get",
        Some(&question()),
        None,
        DBusCallFlags::NO_AUTO_START,
        LIMIT_MS,
        None::<&Cancellable>,
        move |answer| answered(has_host(answer)),
    );
}

fn question() -> glib::Variant {
    (WATCHER, "IsStatusNotifierHostRegistered").to_variant()
}

fn has_host(answer: Result<glib::Variant, glib::Error>) -> bool {
    answer
        .ok()
        .and_then(|answer| answer.try_child_value(0)?.as_variant()?.get::<bool>())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_library_is_an_answer_and_not_a_panic() {
        assert!(!any_loads(&["liblumen-is-not-there.so.1"]));
        assert!(any_loads(&["liblumen-is-not-there.so.1", "libc.so.6"]));
    }

    #[test]
    fn only_a_watcher_that_reports_a_host_counts() {
        let answer = |value: glib::Variant| Ok(glib::Variant::tuple_from_iter([value]));
        assert!(has_host(answer(true.to_variant().to_variant())));
        assert!(!has_host(answer(false.to_variant().to_variant())));
        assert!(!has_host(answer("true".to_variant().to_variant())));
        assert!(!has_host(Err(glib::Error::new(
            gio::DBusError::ServiceUnknown,
            "no watcher"
        ))));
    }
}
