//! Attach to a running process: the processes the picker offers, in the
//! order it offers them, and why an attach failed.
//!
//! The list holds the processes of the current user (another user's cannot
//! be debugged without being an administrator). The editors
//! (`UnrealEditor*.exe`) and the processes that loaded a module from the
//! project's `Binaries` folders (the project's or a plugin's: a game or an
//! editor of this project) come first.

use std::path::{Path, PathBuf};

/// A process the picker offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    /// The executable's name (`UnrealEditor.exe`).
    pub name: String,
    /// The executable's full path, when it can be read.
    pub path: Option<PathBuf>,
    /// The title of its main window, if it has one.
    pub title: Option<String>,
    /// It loaded a module from one of the project's `Binaries` folders.
    pub loads_project: bool,
}

impl ProcessInfo {
    /// An Unreal editor (`UnrealEditor.exe`, `UnrealEditor-Win64-DebugGame.exe`,
    /// `UnrealEditor-Cmd.exe`, UE 4's `UE4Editor.exe`).
    pub fn is_editor(&self) -> bool {
        let name = self.name.to_ascii_lowercase();
        name.ends_with(".exe")
            && (name.starts_with("unrealeditor") || name.starts_with("ue4editor"))
    }
}

/// Sorts the picker's list: the processes that loaded the project's code
/// first, then the other editors, then the rest; by name, then pid, within
/// each group.
pub fn order(processes: &mut [ProcessInfo]) {
    processes.sort_by_cached_key(|p| {
        let group = match (p.loads_project, p.is_editor()) {
            (true, true) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (false, false) => 3,
        };
        (group, p.name.to_lowercase(), p.pid)
    });
}

fn normalized(path: &Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    s.trim_end_matches('\\').to_string()
}

/// `module` (a loaded DLL or the executable) lies in a `Binaries` folder of
/// the project at `root` (its own or a plugin's). Case and `/` vs `\`
/// ignored.
pub fn is_project_module(module: &Path, root: &Path) -> bool {
    let module = normalized(module);
    let root = normalized(root);
    let Some(rest) = module.strip_prefix(&root) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('\\') else {
        return false;
    };
    let mut parts: Vec<&str> = rest.split('\\').collect();
    // The file itself is not a folder.
    parts.pop();
    parts.contains(&"binaries")
}

/// Why `attach` failed, from the host's message (it ends with the HRESULT:
/// its text is in the language of Windows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachError {
    /// An elevated process, another user's, or a protected one: Fennec
    /// must run as administrator.
    AccessDenied,
    /// Anything else, as the host said it.
    Other(String),
}

/// HRESULTs of a denied attach: `E_ACCESSDENIED`, `ERROR_ELEVATION_REQUIRED`,
/// `STATUS_ACCESS_DENIED` (as an NT status, and wrapped in an HRESULT).
const ACCESS_DENIED: [&str; 4] = ["0x80070005", "0x800702e4", "0xc0000022", "0xd0000022"];

impl AttachError {
    pub fn from_message(message: &str) -> AttachError {
        let lower = message.to_ascii_lowercase();
        if ACCESS_DENIED.iter().any(|code| lower.contains(code)) {
            AttachError::AccessDenied
        } else {
            AttachError::Other(message.to_string())
        }
    }
}

/// Whether ending a session kills its debuggee: only a launched one, when
/// asked (`terminateDebuggee`, by default yes). A process Fennec attached to
/// is never killed, whatever the request says.
pub fn kills_debuggee(launched: bool, asked: Option<bool>) -> bool {
    launched && asked.unwrap_or(true)
}

/// The processes of the current user but this one, unordered (see
/// [`order`]); `root` is the project's folder, to tell which ones loaded its
/// code.
#[cfg(windows)]
pub fn processes(root: &Path) -> Vec<ProcessInfo> {
    list::processes(root)
}

#[cfg(not(windows))]
pub fn processes(_root: &Path) -> Vec<ProcessInfo> {
    Vec::new()
}

/// The full path of the executable of `pid`, when it can be read.
#[cfg(windows)]
pub fn executable(pid: u32) -> Option<PathBuf> {
    list::image_path(pid)
}

#[cfg(not(windows))]
pub fn executable(_pid: u32) -> Option<PathBuf> {
    None
}

#[cfg(windows)]
mod list {
    use super::{ProcessInfo, is_project_module};
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
    use windows::Win32::Security::{
        EqualSid, GetTokenInformation, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
    };
    use windows::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SERVER_HANDLE, WTS_PROCESS_INFO_EXW, WTSEnumerateProcessesExW,
        WTSFreeMemoryExW, WTSTypeProcessInfoLevel1,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible,
    };
    use windows::core::{BOOL, PWSTR};

    /// Every session (`WTS_ANY_SESSION`, not in the `windows` crate).
    const WTS_ANY_SESSION: u32 = 0xFFFF_FFFE;

    pub fn processes(root: &Path) -> Vec<ProcessInfo> {
        let Some(user) = current_user() else {
            log::warn!("attach: cannot read the current user");
            return Vec::new();
        };
        let titles = window_titles();
        let windows_dir = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .map(|p| p.to_string_lossy().to_lowercase());
        let own = std::process::id();
        let mut out = Vec::new();
        for (pid, name) in user_processes(&user.sid()) {
            if pid == own || pid == 0 {
                continue;
            }
            let path = image_path(pid);
            // Windows' own programs never load the project's code: their
            // modules are not read.
            let system = match (&path, &windows_dir) {
                (Some(p), Some(w)) => p.to_string_lossy().to_lowercase().starts_with(w.as_str()),
                _ => false,
            };
            let loads_project = !system && modules(pid).iter().any(|m| is_project_module(m, root));
            out.push(ProcessInfo {
                pid,
                name,
                path,
                title: titles.get(&pid).cloned(),
                loads_project,
            });
        }
        out
    }

    /// The `TOKEN_USER` of this process, kept in its buffer.
    struct User(Vec<u64>);

    impl User {
        fn sid(&self) -> PSID {
            // SAFETY: the buffer holds a TOKEN_USER (aligned to u64) whose
            // SID points inside it.
            unsafe { (*(self.0.as_ptr() as *const TOKEN_USER)).User.Sid }
        }
    }

    fn current_user() -> Option<User> {
        // SAFETY: the token handle is closed; the buffer is sized as asked
        // and aligned for TOKEN_USER.
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
            let mut len = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
            let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
            let read = GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr().cast()),
                len,
                &mut len,
            );
            let _ = CloseHandle(token);
            read.ok()?;
            Some(User(buf))
        }
    }

    /// Pid and executable name of every process of `user` (all sessions).
    fn user_processes(user: &PSID) -> Vec<(u32, String)> {
        let mut out = Vec::new();
        // SAFETY: WTS allocates the array of `count` WTS_PROCESS_INFO_EXW,
        // read here and freed below.
        unsafe {
            let mut level = 1u32;
            let mut info = PWSTR::null();
            let mut count = 0u32;
            if let Err(e) = WTSEnumerateProcessesExW(
                Some(WTS_CURRENT_SERVER_HANDLE),
                &mut level,
                WTS_ANY_SESSION,
                &mut info,
                &mut count,
            ) {
                log::warn!("attach: cannot list the processes: {e}");
                return out;
            }
            let list =
                std::slice::from_raw_parts(info.0 as *const WTS_PROCESS_INFO_EXW, count as usize);
            for p in list {
                if p.pUserSid.is_invalid() || EqualSid(p.pUserSid, *user).is_err() {
                    continue;
                }
                let name = if p.pProcessName.is_null() {
                    String::new()
                } else {
                    p.pProcessName.to_string().unwrap_or_default()
                };
                out.push((p.ProcessId, name));
            }
            let _ = WTSFreeMemoryExW(WTSTypeProcessInfoLevel1, info.0 as *const _, count);
        }
        out
    }

    pub(super) fn image_path(pid: u32) -> Option<PathBuf> {
        // SAFETY: the handle is closed; the buffer's size is passed.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = vec![0u16; 32_768];
            let mut len = buf.len() as u32;
            let read = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(handle);
            read.ok()?;
            Some(PathBuf::from(String::from_utf16_lossy(
                &buf[..len as usize],
            )))
        }
    }

    /// The modules loaded by `pid`; none when they cannot be read (an
    /// elevated process, a 32-bit one).
    fn modules(pid: u32) -> Vec<PathBuf> {
        let mut out = Vec::new();
        // SAFETY: the snapshot is closed; the entry is sized.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid) else {
                return out;
            };
            let mut entry = MODULEENTRY32W {
                dwSize: size_of::<MODULEENTRY32W>() as u32,
                ..Default::default()
            };
            let mut ok = Module32FirstW(snap, &mut entry).is_ok();
            while ok {
                out.push(PathBuf::from(wide_str(&entry.szExePath)));
                ok = Module32NextW(snap, &mut entry).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    fn wide_str(chars: &[u16]) -> String {
        let len = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
        String::from_utf16_lossy(&chars[..len])
    }

    /// The title of each process's first visible, unowned, titled window.
    fn window_titles() -> HashMap<u32, String> {
        unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` is the map passed to EnumWindows below, alive
            // during the call; `hwnd` comes from EnumWindows.
            unsafe {
                let titles = &mut *(lparam.0 as *mut HashMap<u32, String>);
                if !IsWindowVisible(hwnd).as_bool()
                    || GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid())
                {
                    return true.into();
                }
                let len = GetWindowTextLengthW(hwnd);
                if len <= 0 {
                    return true.into();
                }
                let mut buf = vec![0u16; len as usize + 1];
                let read = GetWindowTextW(hwnd, &mut buf);
                let title = String::from_utf16_lossy(&buf[..read.max(0) as usize]);
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if !title.trim().is_empty() {
                    titles.entry(pid).or_insert(title);
                }
            }
            true.into()
        }
        let mut titles: HashMap<u32, String> = HashMap::new();
        // SAFETY: the callback only touches `titles` through `lparam`.
        unsafe {
            let _ = EnumWindows(Some(visit), LPARAM(&mut titles as *mut _ as isize));
        }
        titles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, name: &str, loads_project: bool) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: name.into(),
            path: None,
            title: None,
            loads_project,
        }
    }

    #[test]
    fn editors_and_the_project_come_first() {
        let mut list = vec![
            p(9, "explorer.exe", false),
            p(4, "UnrealEditor.exe", false),
            p(8, "Bastion.exe", true),
            p(7, "UnrealEditor-Win64-DebugGame.exe", true),
            p(3, "chrome.exe", false),
            p(2, "UnrealEditor.exe", false),
            p(5, "Code.exe", false),
            p(6, "UE4Editor.exe", false),
        ];
        order(&mut list);
        let pids: Vec<u32> = list.iter().map(|p| p.pid).collect();
        // The project's editor, the project's game, the other editors (by
        // name, then pid), the rest by name.
        assert_eq!(pids, [7, 8, 6, 2, 4, 3, 5, 9]);
    }

    #[test]
    fn editor_names() {
        assert!(p(1, "UnrealEditor.exe", false).is_editor());
        assert!(p(1, "unrealeditor-cmd.EXE", false).is_editor());
        assert!(p(1, "UE4Editor.exe", false).is_editor());
        assert!(!p(1, "UnrealEditor", false).is_editor());
        assert!(!p(1, "MyUnrealEditorTool.exe", false).is_editor());
        assert!(!p(1, "UnrealInsights.exe", false).is_editor());
    }

    #[test]
    fn project_modules_are_under_a_binaries_folder_of_the_project() {
        let root = Path::new(r"C:\Dev\Bastion");
        let yes = |m: &str| is_project_module(Path::new(m), root);
        assert!(yes(
            r"C:\Dev\Bastion\Binaries\Win64\UnrealEditor-Bastion.dll"
        ));
        assert!(yes(r"c:/dev/bastion/binaries/win64/Bastion.exe"));
        assert!(yes(
            r"\\?\C:\Dev\Bastion\Plugins\Combat\Binaries\Win64\UnrealEditor-Combat.dll"
        ));
        // Not the project's binaries.
        assert!(!yes(
            r"C:\Dev\Bastion2\Binaries\Win64\UnrealEditor-Bastion2.dll"
        ));
        assert!(!yes(r"C:\Dev\Bastion\Intermediate\Build\x.dll"));
        assert!(!yes(r"C:\UE\Engine\Binaries\Win64\UnrealEditor-Core.dll"));
        // A file named Binaries is not a folder.
        assert!(!yes(r"C:\Dev\Bastion\Binaries"));
    }

    #[test]
    fn an_attached_process_is_never_killed() {
        assert!(!kills_debuggee(false, None));
        assert!(!kills_debuggee(false, Some(true)));
        assert!(!kills_debuggee(false, Some(false)));
        assert!(kills_debuggee(true, None));
        assert!(kills_debuggee(true, Some(true)));
        assert!(!kills_debuggee(true, Some(false)));
    }

    #[test]
    fn a_denied_attach_is_told_by_its_code() {
        let denied = "cannot attach to process 42: Accès refusé. (0x80070005)";
        assert_eq!(AttachError::from_message(denied), AttachError::AccessDenied);
        assert_eq!(
            AttachError::from_message("cannot attach: elevation (0x800702E4)"),
            AttachError::AccessDenied
        );
        assert_eq!(
            AttachError::from_message("cannot attach to process 42: (0xd0000022)"),
            AttachError::AccessDenied
        );
        let gone = "cannot attach to process 42: Paramètre incorrect. (0x80070057)";
        assert_eq!(
            AttachError::from_message(gone),
            AttachError::Other(gone.into())
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_list_holds_the_users_processes_but_this_one() {
        // A child of this test runs as this user and has a window-less
        // name; this process is left out.
        let mut child = std::process::Command::new("cmd.exe")
            .args(["/c", "ping -n 30 127.0.0.1 >NUL"])
            .spawn()
            .unwrap();
        let list = processes(Path::new(r"C:\no\such\project"));
        let pids: Vec<u32> = list.iter().map(|p| p.pid).collect();
        child.kill().unwrap();
        let _ = child.wait();
        assert!(pids.contains(&child.id()), "{list:#?}");
        assert!(!pids.contains(&std::process::id()));
        let cmd = list.iter().find(|p| p.pid == child.id()).unwrap();
        assert!(cmd.name.eq_ignore_ascii_case("cmd.exe"));
        assert!(cmd.path.is_some());
        assert!(!cmd.loads_project);
    }

    #[cfg(windows)]
    #[test]
    fn a_process_that_loaded_the_projects_binaries_is_marked() {
        // This test's own executable is in `target\debug\deps`: a child
        // running from a "project" whose Binaries holds a copy is marked.
        let t = tempfile::tempdir().unwrap();
        let binaries = t.path().join("Binaries").join("Win64");
        std::fs::create_dir_all(&binaries).unwrap();
        let exe = binaries.join("Game.exe");
        std::fs::copy(
            std::env::var_os("ComSpec").unwrap_or_else(|| r"C:\Windows\System32\cmd.exe".into()),
            &exe,
        )
        .unwrap();
        let mut child = std::process::Command::new(&exe)
            .args(["/c", "ping -n 30 127.0.0.1 >NUL"])
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let list = processes(t.path());
        child.kill().unwrap();
        let _ = child.wait();
        let game = list.iter().find(|p| p.pid == child.id()).expect("listed");
        assert!(game.loads_project, "{game:?}");
    }
}
