use std::ffi::OsString;
use std::path::{Path, PathBuf};

const SYSTEM: &[&str] = &[
    "PATH",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
];

const USER: &[&str] = &[
    "HOME",
    "XDG_CONFIG_HOME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "TMPDIR",
    "TEMP",
    "TMP",
];

const HOMES: &[&str] = if cfg!(windows) {
    &["USERPROFILE", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP"]
} else {
    &["HOME", "TMPDIR"]
};

pub fn for_program(home: &Path) -> Vec<(OsString, OsString)> {
    let mut env = kept(SYSTEM);
    env.extend(HOMES.iter().map(|name| (name.into(), home.into())));
    env.extend(toolchains().map(|folder| ("RUSTUP_HOME".into(), folder.into())));
    env
}

fn toolchains() -> Option<PathBuf> {
    std::env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(std::env::home_dir()?.join(".rustup")))
        .filter(|folder| folder.is_dir())
}

pub fn for_git() -> Vec<(OsString, OsString)> {
    let mut env = kept(SYSTEM);
    env.extend(kept(USER));
    env
}

fn kept(names: &[&str]) -> Vec<(OsString, OsString)> {
    names
        .iter()
        .filter_map(|name| Some((name.into(), std::env::var_os(name)?)))
        .collect()
}
