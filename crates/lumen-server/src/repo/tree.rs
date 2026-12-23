#[cfg(unix)]
pub use unix::Tree;
#[cfg(windows)]
pub use windows::Tree;

#[cfg(unix)]
mod unix {
    use std::io;

    use rustix::process::{Pid, Signal, kill_process_group};
    use tokio::process::{Child, Command};

    pub struct Tree {
        pub child: Child,
        group: Option<Pid>,
        #[cfg(target_os = "linux")]
        mark: String,
    }

    impl Tree {
        pub fn spawn(command: &mut Command, id: &str) -> io::Result<Self> {
            #[cfg(target_os = "linux")]
            linux::hide_own_environment()?;
            command.env(super::MARK, id).process_group(0);
            let child = command.spawn()?;
            let group = child.id().and_then(|id| Pid::from_raw(id as i32));
            Ok(Self {
                child,
                group,
                #[cfg(target_os = "linux")]
                mark: format!("{}={id}", super::MARK),
            })
        }

        pub fn kill(&mut self) {
            let Some(group) = self.group.take() else {
                return;
            };
            let _ = kill_process_group(group, Signal::KILL);
            #[cfg(target_os = "linux")]
            linux::kill_marked(&self.mark);
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            self.kill();
        }
    }

    #[cfg(target_os = "linux")]
    mod linux {
        use std::io;
        use std::time::Duration;

        use rustix::process::{
            DumpableBehavior, Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal,
            set_dumpable_behavior,
        };

        const ROUNDS: usize = 50;

        pub fn hide_own_environment() -> io::Result<()> {
            Ok(set_dumpable_behavior(DumpableBehavior::NotDumpable)?)
        }

        pub fn kill_marked(mark: &str) {
            for _ in 0..ROUNDS {
                let killed = processes().filter(|&pid| kill_if_marked(pid, mark)).count();
                if killed == 0 {
                    return;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            tracing::warn!("programs started by a command are still running");
        }

        fn processes() -> impl Iterator<Item = Pid> {
            std::fs::read_dir("/proc")
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|entry| Pid::from_raw(entry.file_name().to_str()?.parse().ok()?))
        }

        fn kill_if_marked(pid: Pid, mark: &str) -> bool {
            let Ok(process) = pidfd_open(pid, PidfdFlags::empty()) else {
                return false;
            };
            let path = format!("/proc/{}/environ", pid.as_raw_nonzero());
            std::fs::read(path)
                .is_ok_and(|env| env.split(|&b| b == 0).any(|pair| pair == mark.as_bytes()))
                && pidfd_send_signal(process, Signal::KILL).is_ok()
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    use std::ptr;

    use tokio::process::{Child, Command};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    };

    pub struct Tree {
        pub child: Child,
        job: OwnedHandle,
    }

    impl Tree {
        pub fn spawn(command: &mut Command, id: &str) -> io::Result<Self> {
            let job = job()?;
            command
                .env(super::MARK, id)
                .kill_on_drop(true)
                .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW);
            let child = command.spawn()?;
            let (Some(process), Some(id)) = (child.raw_handle(), child.id()) else {
                return Err(io::Error::other("the program ended before it was started"));
            };
            succeeded(unsafe { AssignProcessToJobObject(job.as_raw_handle(), process) })?;
            resume(id)?;
            Ok(Self { child, job })
        }

        pub fn kill(&mut self) {
            unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) };
        }
    }

    fn succeeded(result: i32) -> io::Result<()> {
        match result {
            0 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }

    fn owned(handle: RawHandle) -> io::Result<OwnedHandle> {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    fn job() -> io::Result<OwnedHandle> {
        let job = owned(unsafe { CreateJobObjectW(ptr::null(), ptr::null()) })?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        succeeded(unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
        })?;
        Ok(job)
    }

    fn resume(process: u32) -> io::Result<()> {
        let threads = owned(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) })?;
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut found = unsafe { Thread32First(threads.as_raw_handle(), &mut entry) };
        while found != 0 {
            if entry.th32OwnerProcessID == process {
                let thread =
                    owned(unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) })?;
                return match unsafe { ResumeThread(thread.as_raw_handle()) } {
                    u32::MAX => Err(io::Error::last_os_error()),
                    _ => Ok(()),
                };
            }
            found = unsafe { Thread32Next(threads.as_raw_handle(), &mut entry) };
        }
        Err(io::Error::other("the program has no thread to start"))
    }
}

const MARK: &str = "LUMEN_RUN";
