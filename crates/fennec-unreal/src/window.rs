//! Bringing the editor window to the front, putting the Live Coding console away.

/// Brings the main window of process `pid` to the foreground. Returns false
/// when no visible window was found (or on platforms without support yet).
#[cfg(windows)]
pub fn focus_process_window(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, TRUE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SW_RESTORE, SetForegroundWindow, ShowWindow,
    };

    struct Search {
        pid: u32,
        found: HWND,
    }

    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> i32 {
        // SAFETY: `lparam` is the `Search` passed to EnumWindows below, alive
        // for the duration of the call.
        let search = unsafe { &mut *(lparam as *mut Search) };
        let mut owner_pid = 0u32;
        // SAFETY: valid window handle given by EnumWindows.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut owner_pid);
            if owner_pid == search.pid
                && IsWindowVisible(hwnd) != 0
                && GetWindow(hwnd, GW_OWNER).is_null()
            {
                search.found = hwnd;
                return 0; // stop
            }
        }
        TRUE
    }

    let mut search = Search {
        pid,
        found: std::ptr::null_mut(),
    };
    // SAFETY: the callback only touches `search` through `lparam`.
    unsafe {
        EnumWindows(Some(visit), &mut search as *mut Search as LPARAM);
        if search.found.is_null() {
            return false;
        }
        if IsIconic(search.found) != 0 {
            ShowWindow(search.found, SW_RESTORE);
        }
        SetForegroundWindow(search.found) != 0
    }
}

#[cfg(not(windows))]
pub fn focus_process_window(_pid: u32) -> bool {
    false
}

/// Minimizes the Live Coding console windows (`LiveCodingConsole.exe`); only
/// those started by `editor_pid` when it is known. Minimized rather than
/// hidden: the console restores itself on the next compile and stays in the
/// taskbar. Returns whether a window was minimized.
#[cfg(windows)]
pub fn minimize_live_coding_console(editor_pid: Option<u32>) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, TRUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SW_MINIMIZE, ShowWindow,
    };

    let mut consoles = Vec::new();
    // SAFETY: plain Win32 calls; the snapshot handle is closed below and the
    // entry is a properly sized, initialized PROCESSENTRY32W.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut entry) != 0;
        while ok {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if exe.eq_ignore_ascii_case("LiveCodingConsole.exe")
                && editor_pid.is_none_or(|p| p == entry.th32ParentProcessID)
            {
                consoles.push(entry.th32ProcessID);
            }
            ok = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
    }
    if consoles.is_empty() {
        return false;
    }

    struct Search {
        pids: Vec<u32>,
        found: Vec<HWND>,
    }

    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> i32 {
        // SAFETY: `lparam` is the `Search` passed to EnumWindows below, alive
        // for the duration of the call.
        let search = unsafe { &mut *(lparam as *mut Search) };
        let mut owner_pid = 0u32;
        // SAFETY: valid window handle given by EnumWindows.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut owner_pid);
            if search.pids.contains(&owner_pid)
                && IsWindowVisible(hwnd) != 0
                && IsIconic(hwnd) == 0
                && GetWindow(hwnd, GW_OWNER).is_null()
            {
                search.found.push(hwnd);
            }
        }
        TRUE
    }

    let mut search = Search {
        pids: consoles,
        found: Vec::new(),
    };
    // SAFETY: the callback only touches `search` through `lparam`; the
    // handles come from EnumWindows.
    unsafe {
        EnumWindows(Some(visit), &mut search as *mut Search as LPARAM);
        for &hwnd in &search.found {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
    }
    !search.found.is_empty()
}

#[cfg(not(windows))]
pub fn minimize_live_coding_console(_editor_pid: Option<u32>) -> bool {
    false
}
