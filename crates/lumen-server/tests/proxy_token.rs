use std::path::Path;

use lumen_server::proxy::gate::{TOKEN_FILE, outside_profile_warning, resolve_token, rotate_token};

#[test]
fn token_is_generated_once_and_reused() {
    let dir = tempfile::tempdir().unwrap();
    let first = resolve_token(None, None, dir.path()).unwrap();
    assert!(first.created);
    assert_eq!(
        first.path.as_deref(),
        Some(dir.path().join(TOKEN_FILE).as_path())
    );
    assert!(first.value.len() >= 32);
    let again = resolve_token(None, None, dir.path()).unwrap();
    assert!(!again.created);
    assert_eq!(again.value, first.value);
}

#[test]
fn token_sources_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("given.token");
    std::fs::write(&file, "f".repeat(40)).unwrap();
    std::fs::write(dir.path().join(TOKEN_FILE), "d".repeat(40)).unwrap();
    let env = Some("e".repeat(40));

    let from_file = resolve_token(Some(&file), env.clone(), dir.path()).unwrap();
    assert_eq!(from_file.value, "f".repeat(40));
    let from_env = resolve_token(None, env, dir.path()).unwrap();
    assert_eq!(from_env.value, "e".repeat(40));
    assert!(from_env.path.is_none());
    let from_data = resolve_token(None, Some("  ".into()), dir.path()).unwrap();
    assert_eq!(from_data.value, "d".repeat(40));
}

#[test]
fn trailing_newline_in_token_file_is_trimmed() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("given.token");
    std::fs::write(&file, format!("{}\r\n", "t".repeat(40))).unwrap();
    let token = resolve_token(Some(&file), None, dir.path()).unwrap();
    assert_eq!(token.value, "t".repeat(40));
}

#[test]
fn rotate_replaces_the_token() {
    let dir = tempfile::tempdir().unwrap();
    let old = resolve_token(None, None, dir.path()).unwrap();
    let new = rotate_token(None, dir.path()).unwrap();
    assert_ne!(new.value, old.value);
    assert_eq!(new.path, old.path);
    let read = resolve_token(None, None, dir.path()).unwrap();
    assert_eq!(read.value, new.value);
    assert!(!dir.path().join(format!("{TOKEN_FILE}.new")).exists());

    let file = dir.path().join("nested").join("given.token");
    let made = rotate_token(Some(&file), dir.path()).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), made.value);
}

#[test]
fn warns_on_token_outside_profile() {
    let home = Path::new("/home/someone");
    let inside = home.join(".lumen").join(TOKEN_FILE);
    assert!(outside_profile_warning(&inside, Some(home)).is_none());
    let upper = Path::new("/HOME/SOMEONE/.lumen/proxy.token");
    assert!(outside_profile_warning(upper, Some(home)).is_none());
    let outside = Path::new("/srv/lumen/proxy.token");
    let warning = outside_profile_warning(outside, Some(home)).unwrap();
    assert!(warning.contains("outside %USERPROFILE%"), "{warning}");
    assert!(outside_profile_warning(&inside, None).is_some());
    let sibling = Path::new("/home/someone-else/proxy.token");
    assert!(outside_profile_warning(sibling, Some(home)).is_some());
}

#[cfg(unix)]
#[test]
fn token_file_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    for token in [
        resolve_token(None, None, dir.path()).unwrap(),
        rotate_token(None, dir.path()).unwrap(),
    ] {
        let mode = std::fs::metadata(token.path.unwrap())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
