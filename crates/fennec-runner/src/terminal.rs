//! Opens a command in a new terminal window, then lets it go: the external
//! agent hand-off. Fennec does not wait for the process, read its output or
//! keep it in a job; closing Fennec leaves it running.
//!
//! No shell reads the arguments. Each one reaches the process as it is:
//!
//! - **Windows Terminal** (`wt.exe -d <root> <program> <args>`) is used only
//!   when every argument, the root and the program path are made of
//!   characters that survive what `wt.exe` does to its command line (it
//!   splits commands on `;` and joins the arguments again with naive
//!   quoting) and what `cmd.exe` would do if the program is a `.cmd` shim
//!   (`&`, `|`, `%`, `^`, quotes, parentheses...): letters, digits, spaces
//!   and `\/:._-+@#~'[]{}$` ([`survives_reparsing`]).
//! - Otherwise, and when Windows Terminal is missing, the program is started
//!   directly with `CREATE_NEW_CONSOLE` (a new console window, no
//!   `cmd /c start`): Rust's `Command` quotes each argument for the C
//!   runtime and, for a `.cmd`/`.bat` program, escapes it for `cmd.exe`
//!   (`%`, `^`, `&`, quotes...) or refuses it (a newline). It does not
//!   escape `%` in the batch file's own path, and refuses `^` there since
//!   Rust 1.101, so such a path is refused.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A process to open in a new terminal window, fully described.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalLaunch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    /// Start it in a new console window (`CREATE_NEW_CONSOLE`). False when
    /// `program` is Windows Terminal, which opens its own window.
    pub new_console: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum TerminalError {
    #[error("the command is empty")]
    Empty,
    #[error("`{0}` was not found (Fennec starts .exe, .com, .cmd and .bat programs on the PATH)")]
    NotFound(String),
    /// `cmd.exe` expands `%...%` in the path of the batch file it runs, and
    /// nothing can escape it there; Rust's `Command` refuses `^` too.
    #[error("cannot start `{0}`: a .cmd or .bat path with % or ^ in it is not safe to run")]
    UnsafeBatchPath(String),
    #[error("cannot start `{program}`: {error}")]
    Spawn {
        program: String,
        error: std::io::Error,
    },
}

/// Extensions a program can be started with, in `PATHEXT` order
/// (`.COM;.EXE;.BAT;.CMD` when unset). Scripts that `CreateProcess` cannot
/// start (`.js`, `.vbs`, `.ps1`...) are left out even when listed.
pub fn program_extensions(pathext: Option<&OsStr>) -> Vec<String> {
    const STARTABLE: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];
    let listed = pathext
        .map(|p| p.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| ".com;.exe;.bat;.cmd".into());
    let mut out: Vec<String> = listed
        .split(';')
        .map(str::trim)
        .filter(|e| STARTABLE.contains(e))
        .map(String::from)
        .collect();
    out.dedup();
    if out.is_empty() {
        out = STARTABLE.iter().map(|e| e.to_string()).collect();
    }
    out
}

fn has_extension(name: &Path, exts: &[String]) -> bool {
    name.extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .is_some_and(|e| exts.contains(&e))
}

/// A file that can be opened, including the app execution aliases of
/// `WindowsApps` (`wt.exe`), which are reparse points `is_file` may not
/// follow.
fn is_program_file(p: &Path) -> bool {
    p.is_file() || std::fs::symlink_metadata(p).is_ok_and(|m| !m.is_dir())
}

/// Finds `name` the way a command prompt would, without one: a name with a
/// folder in it is taken relative to `cwd`, a bare name is looked up in
/// each folder of `path`; a name without one of the startable extensions
/// gets each of them in turn (`claude` finds `claude.exe` or the npm shim
/// `claude.cmd`, never the extensionless shell script next to it).
pub fn resolve_program(
    name: &str,
    cwd: &Path,
    path: Option<&OsStr>,
    pathext: Option<&OsStr>,
) -> Option<PathBuf> {
    let exts = program_extensions(pathext);
    let name_path = Path::new(name);
    let candidates = |base: PathBuf| -> Vec<PathBuf> {
        if has_extension(&base, &exts) {
            vec![base]
        } else {
            exts.iter()
                .map(|e| {
                    let mut s: OsString = base.clone().into_os_string();
                    s.push(e);
                    PathBuf::from(s)
                })
                .collect()
        }
    };
    let has_folder = name.contains(['\\', '/']) || name_path.is_absolute();
    let bases: Vec<PathBuf> = if has_folder {
        vec![cwd.join(name_path)]
    } else {
        path.map(|p| std::env::split_paths(p).map(|d| d.join(name)).collect())
            .unwrap_or_default()
    };
    bases
        .into_iter()
        .flat_map(candidates)
        .find(|c| is_program_file(c))
}

/// Whether `s` reaches the process unchanged through Windows Terminal's
/// command line handling and a `cmd.exe` that runs a `.cmd` shim: only
/// letters, digits, spaces and `\/:._-+@#~'[]{}$`, not empty, and no
/// trailing backslash after a space (it would escape the closing quote
/// Windows Terminal adds).
pub fn survives_reparsing(s: &str) -> bool {
    const SAFE: &str = " \\/:._-+@#~'[]{}$";
    !s.is_empty()
        && !(s.ends_with('\\') && s.contains(' '))
        && s.chars().all(|c| c.is_alphanumeric() || SAFE.contains(c))
}

/// A batch file: `cmd.exe` runs it.
fn is_batch(p: &Path) -> bool {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .is_some_and(|e| e == "cmd" || e == "bat")
}

/// How to open `program` (resolved) with `args` at `root`: through Windows
/// Terminal (`wt`, its path, when installed) when nothing can be read
/// differently on the way (see the module doc), else in a new console. A
/// batch file whose path holds `%` or `^` is refused.
pub fn plan(
    program: &Path,
    args: &[String],
    root: &Path,
    wt: Option<&Path>,
) -> Result<TerminalLaunch, TerminalError> {
    let program_text = program.to_string_lossy();
    if is_batch(program) && program_text.contains(['%', '^']) {
        return Err(TerminalError::UnsafeBatchPath(program_text.into_owned()));
    }
    let root_text = root.to_string_lossy();
    // `cmd.exe` drops the quotes around a batch path with a space in it
    // when the arguments are quoted too.
    let batch_with_space = is_batch(program) && program_text.contains(' ');
    let through_wt = survives_reparsing(&program_text)
        && !batch_with_space
        && survives_reparsing(&root_text)
        && args.iter().all(|a| survives_reparsing(a));
    Ok(match wt {
        Some(wt) if through_wt => TerminalLaunch {
            program: wt.to_path_buf(),
            args: ["-d".to_string(), root_text.into_owned()]
                .into_iter()
                .chain(std::iter::once(program_text.into_owned()))
                .chain(args.iter().cloned())
                .collect(),
            cwd: root.to_path_buf(),
            new_console: false,
        },
        _ => TerminalLaunch {
            program: program.to_path_buf(),
            args: args.to_vec(),
            cwd: root.to_path_buf(),
            new_console: true,
        },
    })
}

/// The `Command` of a launch, before its window flags.
fn command(launch: &TerminalLaunch) -> Command {
    let mut cmd = Command::new(&launch.program);
    cmd.args(&launch.args).current_dir(&launch.cwd);
    cmd
}

/// Opens `argv` (program first) in a new terminal window at `root`, using
/// this process's `PATH` and `PATHEXT`, and returns what was started.
/// Standard handles are inherited as they are: a release build of Fennec
/// has none, so the new console provides its own.
pub fn open_in_terminal(argv: &[String], root: &Path) -> Result<TerminalLaunch, TerminalError> {
    let (name, args) = argv.split_first().ok_or(TerminalError::Empty)?;
    let path = std::env::var_os("PATH");
    let pathext = std::env::var_os("PATHEXT");
    let program = resolve_program(name, root, path.as_deref(), pathext.as_deref())
        .ok_or_else(|| TerminalError::NotFound(name.clone()))?;
    let wt = if cfg!(windows) {
        resolve_program("wt", root, path.as_deref(), pathext.as_deref())
    } else {
        None
    };
    let launch = plan(&program, args, root, wt.as_deref())?;
    let mut cmd = command(&launch);
    #[cfg(windows)]
    if launch.new_console {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }
    // Not waited for: the child lives on its own (no job, no pipes).
    cmd.spawn().map_err(|error| TerminalError::Spawn {
        program: launch.program.to_string_lossy().into_owned(),
        error,
    })?;
    Ok(launch)
}

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod tests;
