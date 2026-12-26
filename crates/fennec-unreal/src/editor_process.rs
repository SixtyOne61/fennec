//! Whether the editor of a project runs, without getting in the way of its log.
//!
//! The process list comes first: an `UnrealEditor.exe` whose command line names
//! the `.uproject`. Only when an editor runs whose project cannot be told (its
//! command line is unreadable or does not name a project file, e.g. opened from
//! the project browser) do we fall back to the log share-mode check, which
//! briefly holds a handle on the log.

use crate::log_tail::log_in_use;
use std::path::Path;

/// Executable names of the editor (UE5, then UE4).
const EDITOR_EXES: [&str; 2] = ["unrealeditor.exe", "ue4editor.exe"];

/// `Some(true)` if the editor of `uproject` runs, `Some(false)` if it does not,
/// `None` if it cannot be told on this platform.
pub fn editor_running(uproject: &Path, log: &Path) -> Option<bool> {
    let Some(editors) = editor_command_lines() else {
        return log_in_use(log);
    };
    decide(&editors, uproject, || log_in_use(log))
}

/// Whether an Unreal editor runs, whatever its project.
pub fn any_editor_running() -> bool {
    editor_command_lines().is_some_and(|e| !e.is_empty())
}

/// `editors` holds one entry per running editor process: its command line, or
/// `None` if it could not be read.
fn decide(
    editors: &[Option<String>],
    uproject: &Path,
    fallback: impl FnOnce() -> Option<bool>,
) -> Option<bool> {
    if editors.is_empty() {
        return Some(false);
    }
    if editors
        .iter()
        .flatten()
        .any(|c| mentions_project(c, uproject))
    {
        return Some(true);
    }
    let unknown = editors
        .iter()
        .any(|c| c.as_deref().is_none_or(|c| !names_a_project(c)));
    if unknown { fallback() } else { Some(false) }
}

fn normalize(s: &str) -> String {
    s.replace('"', "").replace('/', "\\").to_lowercase()
}

/// `true` if `cmdline` contains the path of `uproject` as a whole argument
/// (case, slashes and quotes ignored).
fn mentions_project(cmdline: &str, uproject: &Path) -> bool {
    let line = normalize(cmdline);
    let path = normalize(&uproject.to_string_lossy());
    if path.is_empty() {
        return false;
    }
    line.match_indices(&path).any(|(i, _)| {
        let before = line[..i].chars().next_back();
        let after = line[i + path.len()..].chars().next();
        before.is_none_or(|c| c.is_whitespace() || c == '=')
            && after.is_none_or(char::is_whitespace)
    })
}

fn names_a_project(cmdline: &str) -> bool {
    normalize(cmdline).contains(".uproject")
}

#[cfg(windows)]
fn editor_command_lines() -> Option<Vec<Option<String>>> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    // SAFETY: plain Win32 calls; the snapshot handle is closed below and the
    // entry is a properly sized, initialized PROCESSENTRY32W.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut out = Vec::new();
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
            let exe = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            if EDITOR_EXES.contains(&exe.as_str()) {
                out.push(command_line(entry.th32ProcessID));
            }
            ok = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
        Some(out)
    }
}

/// Command line of another process of the same user (Windows 8.1+).
#[cfg(windows)]
fn command_line(pid: u32) -> Option<String> {
    use windows_sys::Wdk::System::Threading::{
        NtQueryInformationProcess, ProcessCommandLineInformation,
    };
    use windows_sys::Win32::Foundation::{CloseHandle, UNICODE_STRING};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    // SAFETY: the handle is checked and closed; the buffer is u64-aligned and
    // its size is passed, so NtQueryInformationProcess writes within it. On
    // success it holds a UNICODE_STRING whose Buffer points inside it.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = vec![0u64; 4096]; // 32 KiB, the maximum command line length
        let bytes = (buf.len() * size_of::<u64>()) as u32;
        let mut written = 0u32;
        let status = NtQueryInformationProcess(
            handle,
            ProcessCommandLineInformation,
            buf.as_mut_ptr().cast(),
            bytes,
            &mut written,
        );
        CloseHandle(handle);
        if status < 0 {
            return None;
        }
        let s = &*(buf.as_ptr() as *const UNICODE_STRING);
        if s.Buffer.is_null() {
            return None;
        }
        let chars = std::slice::from_raw_parts(s.Buffer, usize::from(s.Length) / 2);
        Some(String::from_utf16_lossy(chars))
    }
}

#[cfg(not(windows))]
fn editor_command_lines() -> Option<Vec<Option<String>>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn project() -> PathBuf {
        PathBuf::from(r"C:\Projects\Space L\SpaceL.uproject")
    }

    #[test]
    fn matches_the_project_path_whatever_the_case_slashes_and_quotes() {
        let p = project();
        assert!(mentions_project(
            r#""D:\UE_5.7\Engine\Binaries\Win64\UnrealEditor.exe" "C:\Projects\Space L\SpaceL.uproject" -log"#,
            &p
        ));
        assert!(mentions_project(
            r#"UnrealEditor.exe "c:/projects/space l/spacel.uproject""#,
            &p
        ));
        assert!(mentions_project(
            r#"UnrealEditor.exe -project="C:\Projects\Space L\SpaceL.uproject""#,
            &p
        ));
    }

    #[test]
    fn ignores_other_projects_and_longer_paths() {
        let p = project();
        assert!(!mentions_project(
            r#"UnrealEditor.exe "C:\Projects\Other\Other.uproject""#,
            &p
        ));
        assert!(!mentions_project(
            r#"UnrealEditor.exe "C:\Projects\Space L\SpaceL.uproject.bak""#,
            &p
        ));
        assert!(!mentions_project(
            r#"UnrealEditor.exe "D:\C:\Projects\Space L\SpaceL.uproject""#,
            &p
        ));
    }

    #[test]
    fn decides_without_touching_the_log_when_it_can() {
        let p = project();
        let never = || -> Option<bool> { panic!("log checked") };
        assert_eq!(decide(&[], &p, never), Some(false));
        let ours = Some(format!(r#"UnrealEditor.exe "{}""#, p.display()));
        let other = Some(r#"UnrealEditor.exe "C:\B\B.uproject""#.to_string());
        assert_eq!(decide(&[other.clone(), ours], &p, never), Some(true));
        assert_eq!(decide(&[other], &p, never), Some(false));
    }

    #[cfg(windows)]
    #[test]
    fn reads_a_real_command_line() {
        let line = command_line(std::process::id()).expect("own command line");
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_stem().unwrap().to_string_lossy().to_lowercase();
        assert!(line.to_lowercase().contains(&name), "{line}");
        assert!(editor_command_lines().is_some());
    }

    #[test]
    fn falls_back_to_the_log_when_an_editor_project_is_unknown() {
        let p = project();
        let browser = Some(r#""D:\UE\UnrealEditor.exe""#.to_string());
        assert_eq!(decide(&[browser], &p, || Some(true)), Some(true));
        assert_eq!(decide(&[None], &p, || Some(false)), Some(false));
    }
}
