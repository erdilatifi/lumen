#[cfg(unix)]
pub use unix::Tree;
#[cfg(target_os = "linux")]
pub use unix::linux::stop_leftovers;
#[cfg(windows)]
pub use windows::Tree;

#[cfg(not(target_os = "linux"))]
pub fn stop_leftovers() {}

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
            {
                linux::hide_own_environment()?;
                command.env(linux::OWNER, linux::Owner::this()?.mark());
            }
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
            linux::kill_with(|pair| pair == self.mark.as_bytes());
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            self.kill();
        }
    }

    #[cfg(target_os = "linux")]
    pub mod linux {
        use std::io;
        use std::time::Duration;

        use rustix::io::Errno;
        use rustix::process::{
            DumpableBehavior, Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal,
            set_dumpable_behavior, test_kill_process,
        };

        pub const OWNER: &str = "LUMEN_OWNER";
        const ROUNDS: usize = 50;
        const START_TIME_AFTER_NAME: usize = 19;

        pub struct Owner {
            namespace: String,
            pid: Pid,
            started: String,
        }

        impl Owner {
            pub fn this() -> io::Result<Self> {
                let namespace = std::fs::read_link("/proc/self/ns/pid")?;
                let stat = std::fs::read_to_string("/proc/self/stat")?;
                let (_, started) = state_and_start(&stat)
                    .ok_or_else(|| io::Error::other("the start time of Lumen is not readable"))?;
                Ok(Self {
                    namespace: namespace.to_string_lossy().into_owned(),
                    pid: rustix::process::getpid(),
                    started: started.into(),
                })
            }

            pub fn mark(&self) -> String {
                let pid = self.pid.as_raw_nonzero();
                format!("{pid} {} {}", self.started, self.namespace)
            }

            fn read(mark: &str) -> Option<Self> {
                let mut parts = mark.splitn(3, ' ');
                Some(Self {
                    pid: Pid::from_raw(parts.next()?.parse().ok()?)?,
                    started: parts.next()?.into(),
                    namespace: parts.next()?.into(),
                })
            }

            fn has_ended(&self) -> bool {
                match std::fs::read_to_string(format!("/proc/{}/stat", self.pid.as_raw_nonzero())) {
                    Ok(stat) => state_and_start(&stat).is_some_and(|(state, started)| {
                        matches!(state, "Z" | "X") || started != self.started
                    }),
                    Err(_) => test_kill_process(self.pid) == Err(Errno::SRCH),
                }
            }
        }

        fn state_and_start(stat: &str) -> Option<(&str, &str)> {
            let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
            let state = fields.next()?;
            Some((state, fields.nth(START_TIME_AFTER_NAME - 1)?))
        }

        pub fn stop_leftovers() {
            let Ok(this) = Owner::this() else {
                return;
            };
            kill_with(|pair| {
                std::str::from_utf8(pair)
                    .ok()
                    .and_then(|pair| pair.strip_prefix(OWNER)?.strip_prefix('='))
                    .and_then(Owner::read)
                    .is_some_and(|owner| owner.namespace == this.namespace && owner.has_ended())
            });
        }

        pub fn hide_own_environment() -> io::Result<()> {
            Ok(set_dumpable_behavior(DumpableBehavior::NotDumpable)?)
        }

        pub fn kill_with(marked: impl Fn(&[u8]) -> bool) {
            for _ in 0..ROUNDS {
                let killed = others().filter(|&pid| kill_if(pid, &marked)).count();
                if killed == 0 {
                    return;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            tracing::warn!("programs started by a command are still running");
        }

        fn others() -> impl Iterator<Item = Pid> {
            let this = rustix::process::getpid();
            std::fs::read_dir("/proc")
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|entry| Pid::from_raw(entry.file_name().to_str()?.parse().ok()?))
                .filter(move |&pid| pid != this)
        }

        fn kill_if(pid: Pid, marked: &impl Fn(&[u8]) -> bool) -> bool {
            let Ok(process) = pidfd_open(pid, PidfdFlags::empty()) else {
                return false;
            };
            let path = format!("/proc/{}/environ", pid.as_raw_nonzero());
            std::fs::read(path).is_ok_and(|env| env.split(|&b| b == 0).any(marked))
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
