const NAME: &str = "Lumen";

#[cfg(target_os = "linux")]
pub fn show(_identifier: &str, words: &str) -> Result<(), String> {
    use gio::{BusType, Cancellable, DBusCallFlags};

    const SERVICE: &str = "org.freedesktop.Notifications";
    const PATH: &str = "/org/freedesktop/Notifications";
    const LIMIT_MS: i32 = 10_000;

    let bus = gio::bus_get_sync(BusType::Session, None::<&Cancellable>)
        .map_err(|error| error.to_string())?;
    let shown = bus.call_sync(
        Some(SERVICE),
        PATH,
        SERVICE,
        "Notify",
        Some(&message(words)),
        None,
        DBusCallFlags::NONE,
        LIMIT_MS,
        None::<&Cancellable>,
    );
    std::mem::forget(bus);
    shown.map(drop).map_err(|error| error.to_string())
}

#[cfg(target_os = "linux")]
fn message(words: &str) -> gio::glib::Variant {
    use std::collections::HashMap;

    use gio::glib::Variant;
    use gio::prelude::ToVariant;

    const ICON: &str = "lumen-desktop";
    const REPLACES_NONE: u32 = 0;
    const AS_LONG_AS_USUAL: i32 = -1;

    (
        NAME,
        REPLACES_NONE,
        ICON,
        NAME,
        words,
        Vec::<String>::new(),
        HashMap::<String, Variant>::new(),
        AS_LONG_AS_USUAL,
    )
        .to_variant()
}

#[cfg(windows)]
pub fn show(identifier: &str, words: &str) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut toast = notify_rust::Notification::new();
    toast.summary(NAME).body(words);
    if is_installed(&program) {
        toast.app_id(identifier);
    }
    toast.show().map(drop).map_err(|error| error.to_string())
}

#[cfg(windows)]
fn is_installed(program: &std::path::Path) -> bool {
    !program.parent().is_some_and(|folder| {
        folder.ends_with(r"target\debug") || folder.ends_with(r"target\release")
    })
}

#[cfg(target_os = "macos")]
pub fn show(identifier: &str, words: &str) -> Result<(), String> {
    let _ = notify_rust::set_application(identifier);
    notify_rust::Notification::new()
        .summary(NAME)
        .body(words)
        .show()
        .map(drop)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn a_notice_has_the_form_that_the_desktop_expects() {
        let message = super::message("Your documents are ready.");
        assert_eq!(message.type_().as_str(), "(susssasa{sv}i)");
        assert_eq!(message.child_value(0).str(), Some("Lumen"));
        assert_eq!(message.child_value(2).str(), Some("lumen-desktop"));
        assert_eq!(
            message.child_value(4).str(),
            Some("Your documents are ready.")
        );
    }

    #[cfg(windows)]
    #[test]
    fn only_the_installed_program_speaks_under_its_own_name() {
        let is_installed = |program: &str| super::is_installed(std::path::Path::new(program));
        assert!(is_installed(
            r"C:\Users\me\AppData\Local\Lumen\lumen-desktop.exe"
        ));
        assert!(!is_installed(r"C:\lumen\target\debug\lumen-desktop.exe"));
        assert!(!is_installed(r"C:\lumen\target\release\lumen-desktop.exe"));
    }
}
