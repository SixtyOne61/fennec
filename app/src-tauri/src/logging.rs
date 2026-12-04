//! File logger and panic hook (`%LOCALAPPDATA%\Fennec\logs\`).
//!
//! The release build has no console (`windows_subsystem = "windows"`) and
//! `panic = "abort"`, so without this nothing survives a crash. The logger is
//! a tiny hand-written [`log::Log`]: no thread, one unbuffered write per
//! record (so a record is on disk when the call returns), size-based rotation.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Name of the active log file; old ones are `fennec.1.log`, `fennec.2.log`.
const LOG_NAME: &str = "fennec";
/// Rotation threshold, in bytes.
const MAX_BYTES: u64 = 512 * 1024;
/// Rotated files kept next to the active one.
const KEEP: usize = 2;

/// `%LOCALAPPDATA%\Fennec\logs`; `None` when the system has no such folder.
pub fn logs_dir() -> Option<PathBuf> {
    let base = directories::BaseDirs::new()?;
    Some(base.data_local_dir().join("Fennec").join("logs"))
}

/// Level from `FENNEC_LOG` (`error`, `warn`, `info`, `debug`, `trace`, `off`);
/// info when unset or unknown.
pub fn level_from_env(value: Option<&str>) -> LevelFilter {
    value
        .and_then(|v| v.trim().parse::<LevelFilter>().ok())
        .unwrap_or(LevelFilter::Info)
}

/// Writes records to `<dir>/fennec.log`, rotating by size.
pub struct FileLogger {
    level: LevelFilter,
    stderr: bool,
    max_bytes: u64,
    keep: usize,
    /// `None`: no file, records only go to stderr (when enabled).
    dir: Option<PathBuf>,
    file: Mutex<Option<(File, u64)>>,
}

impl FileLogger {
    pub fn new(
        dir: Option<PathBuf>,
        level: LevelFilter,
        stderr: bool,
        max_bytes: u64,
        keep: usize,
    ) -> Self {
        let file = dir.as_deref().and_then(|d| {
            let _ = fs::create_dir_all(d);
            Self::open(d)
        });
        Self {
            level,
            stderr,
            max_bytes,
            keep,
            dir,
            file: Mutex::new(file),
        }
    }

    fn path(dir: &Path, index: usize) -> PathBuf {
        if index == 0 {
            dir.join(format!("{LOG_NAME}.log"))
        } else {
            dir.join(format!("{LOG_NAME}.{index}.log"))
        }
    }

    fn open(dir: &Path) -> Option<(File, u64)> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(Self::path(dir, 0))
            .ok()?;
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        Some((file, size))
    }

    /// `fennec.log` -> `fennec.1.log` -> ... -> `fennec.<keep>.log`; the
    /// oldest is dropped.
    fn rotate(&self, dir: &Path) {
        let _ = fs::remove_file(Self::path(dir, self.keep));
        for i in (0..self.keep).rev() {
            let _ = fs::rename(Self::path(dir, i), Self::path(dir, i + 1));
        }
    }

    /// Appends one already formatted line (with its `\n`).
    fn write_line(&self, line: &str) {
        let Some(dir) = &self.dir else { return };
        let mut guard = self.file.lock().unwrap_or_else(|p| p.into_inner());
        let len = line.len() as u64;
        if let Some((_, size)) = guard.as_ref()
            && *size > 0
            && *size + len > self.max_bytes
        {
            *guard = None; // close before renaming (Windows)
            self.rotate(dir);
        }
        if guard.is_none() {
            *guard = Self::open(dir);
        }
        if let Some((file, size)) = guard.as_mut()
            && file.write_all(line.as_bytes()).is_ok()
        {
            *size += len;
        }
    }
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= self.level
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format_record(
            SystemTime::now(),
            record.level(),
            record.target(),
            &record.args().to_string(),
        );
        if self.stderr {
            eprint!("{line}");
        }
        self.write_line(&line);
    }

    fn flush(&self) {}
}

/// `2026-12-04T12:34:56.789Z INFO  target message\n`, on one line (newlines
/// of the message are escaped).
pub fn format_record(time: SystemTime, level: Level, target: &str, message: &str) -> String {
    let message = message
        .trim_end()
        .replace("\r\n", "\\n")
        .replace('\n', "\\n");
    format!("{} {:<5} {target} {message}\n", iso_utc(time), level)
}

/// UTC timestamp, `2026-12-04T12:34:56.789Z`.
fn iso_utc(time: SystemTime) -> String {
    let d = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs();
    let (y, m, day) = civil_from_days((secs / 86_400) as i64);
    let rem = secs % 86_400;
    format!(
        "{y:04}-{m:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        d.subsec_millis()
    )
}

/// Same instant as a file name part: `20261204T123456Z`.
fn compact_utc(time: SystemTime) -> String {
    let iso = iso_utc(time);
    let without_millis = iso.split('.').next().unwrap_or_default();
    format!("{}Z", without_millis.replace(['-', ':'], ""))
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The text of a crash report.
pub fn crash_report(thread: &str, message: &str, location: &str, backtrace: &str) -> String {
    format!(
        "Fennec {} crashed\nthread: {thread}\nat: {location}\n\n{message}\n\nbacktrace:\n{backtrace}\n",
        env!("CARGO_PKG_VERSION")
    )
}

/// Writes `crash-<timestamp>.txt` in `dir`; returns its path.
pub fn write_crash_file(dir: &Path, time: SystemTime, report: &str) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("crash-{}.txt", compact_utc(time)));
    fs::write(&path, report)?;
    Ok(path)
}

/// Installs the logger and the panic hook; call first in `run()`. Without a
/// local data folder nothing is written to disk (debug builds still print to
/// stderr).
pub fn init() {
    let level = level_from_env(std::env::var("FENNEC_LOG").ok().as_deref());
    let dir = logs_dir();
    let logger = FileLogger::new(dir.clone(), level, cfg!(debug_assertions), MAX_BYTES, KEEP);
    if log::set_logger(Box::leak(Box::new(logger))).is_ok() {
        log::set_max_level(level);
    }
    install_panic_hook(dir);
}

fn install_panic_hook(dir: Option<PathBuf>) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("<unnamed>");
        let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "<non-string panic payload>".to_string()
        };
        let location = info
            .location()
            .map_or_else(|| "<unknown>".to_string(), |l| l.to_string());
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        log::error!("panic in thread '{name}' at {location}: {message}\n{backtrace}");
        if let Some(dir) = &dir {
            let report = crash_report(name, &message, &location, &backtrace);
            let _ = write_crash_file(dir, SystemTime::now(), &report);
        }
        previous(info);
    }));
}

#[cfg(test)]
#[path = "logging_tests.rs"]
mod tests;
