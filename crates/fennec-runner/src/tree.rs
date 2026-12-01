//! Process tree control: a Job Object on Windows, a process group on Unix.

use std::process::{Child, Command};

#[cfg(windows)]
pub use windows::ProcessTree;

#[cfg(unix)]
pub use unix::ProcessTree;

#[cfg(windows)]
pub fn prepare(cmd: &mut Command, hide_window: bool) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if hide_window {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

#[cfg(unix)]
pub fn prepare(cmd: &mut Command, _hide_window: bool) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

#[cfg(windows)]
mod windows {
    use super::Child;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    pub struct ProcessTree {
        job: HANDLE,
    }

    // The job handle is only used behind a Mutex.
    unsafe impl Send for ProcessTree {}

    impl ProcessTree {
        /// Puts `child` (and everything it spawns later) in a new job.
        /// With `kill_on_exit`, closing Fennec also kills the tree.
        pub fn attach(child: &Child, kill_on_exit: bool) -> std::io::Result<Self> {
            // SAFETY: plain Win32 calls with valid arguments; every handle is
            // checked and owned by the returned value.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let tree = Self { job };
                if kill_on_exit {
                    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                    let ok = SetInformationJobObject(
                        job,
                        JobObjectExtendedLimitInformation,
                        &info as *const _ as *const _,
                        std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                    );
                    if ok == 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                if AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(tree)
            }
        }

        pub fn kill(&mut self) {
            // SAFETY: `self.job` is a valid job handle until drop.
            unsafe {
                TerminateJobObject(self.job, 1);
            }
        }
    }

    impl Drop for ProcessTree {
        fn drop(&mut self) {
            // SAFETY: closing the handle we own exactly once.
            unsafe {
                CloseHandle(self.job);
            }
        }
    }
}

#[cfg(unix)]
mod unix {
    use super::Child;

    pub struct ProcessTree {
        pgid: i32,
    }

    impl ProcessTree {
        /// The child leads its own process group (see `prepare`).
        /// `kill_on_exit` is not enforced on Unix.
        pub fn attach(child: &Child, _kill_on_exit: bool) -> std::io::Result<Self> {
            Ok(Self {
                pgid: child.id() as i32,
            })
        }

        pub fn kill(&mut self) {
            // SAFETY: signalling a process group we created.
            unsafe {
                libc::kill(-self.pgid, libc::SIGTERM);
            }
            let pgid = self.pgid;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                // SAFETY: as above; harmless if the group is already gone.
                unsafe {
                    libc::kill(-pgid, libc::SIGKILL);
                }
            });
        }
    }
}
