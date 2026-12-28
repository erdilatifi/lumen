use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access(system::Rules);

impl Access {
    pub fn of(path: &Path) -> io::Result<Self> {
        system::rules_of(path).map(Self)
    }
}

pub fn new_file(path: &Path, access: Option<&Access>) -> io::Result<File> {
    match access {
        Some(Access(rules)) => system::new_file(path, rules),
        None => OpenOptions::new().write(true).create_new(true).open(path),
    }
}

pub fn private_file(path: &Path) -> io::Result<File> {
    system::private_file(path)
}

pub fn private_folder(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        made => made?,
    }
    system::make_private(path)
}

#[cfg(unix)]
mod system {
    use std::fs::{self, File, OpenOptions, Permissions};
    use std::io;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::path::Path;

    pub type Rules = u32;

    pub fn rules_of(path: &Path) -> io::Result<Rules> {
        Ok(fs::metadata(path)?.permissions().mode() & 0o7777)
    }

    pub fn new_file(path: &Path, rules: &Rules) -> io::Result<File> {
        let file = private_file(path)?;
        file.set_permissions(Permissions::from_mode(*rules))?;
        Ok(file)
    }

    pub fn private_file(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }

    pub fn make_private(folder: &Path) -> io::Result<()> {
        fs::set_permissions(folder, Permissions::from_mode(0o700))
    }
}

#[cfg(windows)]
mod system {
    use std::ffi::c_void;
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_SUCCESS, GENERIC_WRITE, HANDLE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
        ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
        SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        DACL_SECURITY_INFORMATION, GetTokenInformation, SetKernelObjectSecurity, TOKEN_QUERY,
        TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, GetVolumeInformationByHandleW, READ_CONTROL, WRITE_DAC,
    };
    use windows_sys::Win32::System::SystemServices::FILE_PERSISTENT_ACLS;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    pub type Rules = String;

    struct FromSystem(*mut c_void);

    impl Drop for FromSystem {
        fn drop(&mut self) {
            unsafe { LocalFree(self.0) };
        }
    }

    pub fn rules_of(path: &Path) -> io::Result<Rules> {
        rules(&open_for_rules(path, READ_CONTROL)?)
    }

    pub fn new_file(path: &Path, rules: &Rules) -> io::Result<File> {
        let file = OpenOptions::new()
            .access_mode(GENERIC_WRITE | READ_CONTROL | WRITE_DAC)
            .share_mode(0)
            .create_new(true)
            .write(true)
            .open(path)?;
        set_rules(&file, rules)?;
        Ok(file)
    }

    pub fn private_file(path: &Path) -> io::Result<File> {
        OpenOptions::new().write(true).create_new(true).open(path)
    }

    pub fn make_private(folder: &Path) -> io::Result<()> {
        let folder = open_for_rules(folder, READ_CONTROL | WRITE_DAC)?;
        let user = user()?;
        set_rules(&folder, &format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)"))
    }

    fn open_for_rules(path: &Path, access: u32) -> io::Result<File> {
        OpenOptions::new()
            .access_mode(access)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
    }

    fn rules(file: &File) -> io::Result<Rules> {
        let mut found = null_mut();
        let status = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut found,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        written(&FromSystem(found))
    }

    fn written(descriptor: &FromSystem) -> io::Result<Rules> {
        let mut text = null_mut();
        done(unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor.0,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                null_mut(),
            )
        })?;
        Ok(text_of(text))
    }

    fn descriptor(rules: &str) -> io::Result<FromSystem> {
        let text: Vec<u16> = rules.encode_utf16().chain([0]).collect();
        let mut made = null_mut();
        done(unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut made,
                null_mut(),
            )
        })?;
        Ok(FromSystem(made))
    }

    fn keeps_rules(file: &File) -> io::Result<bool> {
        let mut flags = 0;
        done(unsafe {
            GetVolumeInformationByHandleW(
                file.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                &mut flags,
                null_mut(),
                0,
            )
        })?;
        Ok(flags & FILE_PERSISTENT_ACLS != 0)
    }

    fn set_rules(file: &File, wanted: &str) -> io::Result<()> {
        if !keeps_rules(file)? {
            return Ok(());
        }
        let made = descriptor(&wanted.replacen("AI", "ARAI", 1))?;
        done(unsafe {
            SetKernelObjectSecurity(file.as_raw_handle(), DACL_SECURITY_INFORMATION, made.0)
        })?;
        let wanted = written(&descriptor(wanted)?)?;
        match rules(file)? {
            now if now == wanted => Ok(()),
            now => Err(io::Error::other(format!(
                "the access rules of a file could not be kept: {now} instead of {wanted}"
            ))),
        }
    }

    fn user() -> io::Result<String> {
        let mut token: HANDLE = null_mut();
        done(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) })?;
        let mut held = [0u64; 32];
        let mut length = 0;
        let read = done(unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                held.as_mut_ptr().cast(),
                size_of_val(&held) as u32,
                &mut length,
            )
        });
        unsafe { CloseHandle(token) };
        read?;
        let user = unsafe { &*held.as_ptr().cast::<TOKEN_USER>() };
        let mut text = null_mut();
        done(unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) })?;
        Ok(text_of(text))
    }

    fn text_of(text: *mut u16) -> String {
        let text = FromSystem(text.cast());
        let start = text.0.cast::<u16>().cast_const();
        let length = (0..)
            .take_while(|&at| unsafe { *start.add(at) } != 0)
            .count();
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(start, length) })
    }

    fn done(result: i32) -> io::Result<()> {
        match result {
            0 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::process::Command;

    use super::*;

    fn icacls(path: &Path, arguments: &[&str]) {
        let done = Command::new("icacls")
            .arg(path)
            .args(arguments)
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    }

    #[test]
    fn a_new_file_takes_the_rules_of_another_one() {
        let dir = tempfile::tempdir().unwrap();
        let cases: [&[&str]; 4] = [
            &[],
            &["/inheritance:r", "/grant:r", "*S-1-3-4:F"],
            &["/inheritance:d"],
            &["/grant", "*S-1-1-0:R", "/deny", "*S-1-5-7:R"],
        ];
        for (number, arguments) in cases.iter().enumerate() {
            let old = dir.path().join(format!("old-{number}"));
            fs::write(&old, "x").unwrap();
            if !arguments.is_empty() {
                icacls(&old, arguments);
            }
            let access = Access::of(&old).unwrap();
            let new = dir.path().join(format!("new-{number}"));
            new_file(&new, Some(&access)).unwrap();
            assert_eq!(Access::of(&new).unwrap(), access);
            let moved = dir.path().join("inner");
            private_folder(&moved).unwrap();
            let elsewhere = moved.join(format!("new-{number}"));
            new_file(&elsewhere, Some(&access)).unwrap();
            assert_eq!(Access::of(&elsewhere).unwrap(), access);
        }
    }

    #[test]
    fn a_private_folder_lets_nobody_else_in() {
        let dir = tempfile::tempdir().unwrap();
        icacls(dir.path(), &["/grant", "*S-1-1-0:(OI)(CI)R"]);
        let open = dir.path().join("open");
        new_file(&open, None).unwrap();
        assert!(Access::of(&open).unwrap().0.contains(";WD)"));
        let folder = dir.path().join("private");
        for _ in 0..2 {
            private_folder(&folder).unwrap();
        }
        private_file(&folder.join("copy")).unwrap();
        let rules = Access::of(&folder.join("copy")).unwrap().0;
        assert!(!rules.contains(";WD)"), "{rules}");
        assert_eq!(rules.matches("(A;").count(), 2, "{rules}");
        fs::write(folder.join("copy"), "x").unwrap();
    }
}
