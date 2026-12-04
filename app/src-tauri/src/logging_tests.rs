use super::*;
use std::time::Duration;

fn logger(dir: &Path, level: LevelFilter, max: u64) -> FileLogger {
    FileLogger::new(Some(dir.to_path_buf()), level, false, max, 2)
}

fn emit(l: &FileLogger, level: Level, msg: &str) {
    l.log(
        &Record::builder()
            .level(level)
            .target("t")
            .args(format_args!("{msg}"))
            .build(),
    );
}

/// 2026-12-04T12:34:56Z.
const SECS: u64 = 1_796_387_696;

#[test]
fn record_format_is_one_line() {
    let t = UNIX_EPOCH + Duration::from_millis(SECS * 1000 + 789);
    let line = format_record(t, Level::Warn, "fennec::x", "a\nb\r\nc\n");
    assert_eq!(line, "2026-12-04T12:34:56.789Z WARN  fennec::x a\\nb\\nc\n");
}

#[test]
fn civil_dates() {
    assert_eq!(civil_from_days(0), (1970, 1, 1));
    assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    assert_eq!(
        compact_utc(UNIX_EPOCH + Duration::from_secs(SECS)),
        "20261204T123456Z"
    );
}

#[test]
fn env_level() {
    assert_eq!(level_from_env(None), LevelFilter::Info);
    assert_eq!(level_from_env(Some("debug")), LevelFilter::Debug);
    assert_eq!(level_from_env(Some(" OFF ")), LevelFilter::Off);
    assert_eq!(level_from_env(Some("nonsense")), LevelFilter::Info);
}

#[test]
fn level_filter() {
    let dir = tempfile::tempdir().unwrap();
    let l = logger(dir.path(), LevelFilter::Info, 10_000);
    emit(&l, Level::Debug, "hidden");
    emit(&l, Level::Info, "shown");
    emit(&l, Level::Error, "boom");
    let text = fs::read_to_string(dir.path().join("fennec.log")).unwrap();
    assert!(!text.contains("hidden"));
    assert!(text.contains("INFO  t shown"));
    assert!(text.contains("ERROR t boom"));

    let dir = tempfile::tempdir().unwrap();
    let l = logger(dir.path(), LevelFilter::Debug, 10_000);
    emit(&l, Level::Debug, "now shown");
    let text = fs::read_to_string(dir.path().join("fennec.log")).unwrap();
    assert!(text.contains("now shown"));
}

#[test]
fn rotation_keeps_two_old_files() {
    let dir = tempfile::tempdir().unwrap();
    let l = logger(dir.path(), LevelFilter::Info, 200);
    for i in 0..40 {
        emit(&l, Level::Info, &format!("message number {i:03}"));
    }
    let size = |n: &str| fs::metadata(dir.path().join(n)).map(|m| m.len());
    assert!(size("fennec.log").unwrap() <= 200);
    assert!(size("fennec.1.log").unwrap() <= 200);
    assert!(size("fennec.2.log").unwrap() <= 200);
    assert!(!dir.path().join("fennec.3.log").exists());
    // The newest record is in the active file, the oldest were dropped.
    let active = fs::read_to_string(dir.path().join("fennec.log")).unwrap();
    assert!(active.contains("message number 039"));
    let all: String = ["fennec.log", "fennec.1.log", "fennec.2.log"]
        .iter()
        .map(|n| fs::read_to_string(dir.path().join(n)).unwrap())
        .collect();
    assert!(!all.contains("message number 000"));
}

#[test]
fn reopens_and_appends_to_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    emit(
        &logger(dir.path(), LevelFilter::Info, 10_000),
        Level::Info,
        "first",
    );
    emit(
        &logger(dir.path(), LevelFilter::Info, 10_000),
        Level::Info,
        "second",
    );
    let text = fs::read_to_string(dir.path().join("fennec.log")).unwrap();
    assert_eq!(text.lines().count(), 2);
}

#[test]
fn crash_file_holds_the_report() {
    let dir = tempfile::tempdir().unwrap();
    let report = crash_report("worker", "oops", "a.rs:1:2", "frame 0");
    let t = UNIX_EPOCH + Duration::from_secs(SECS);
    let path = write_crash_file(dir.path(), t, &report).unwrap();
    assert_eq!(path.file_name().unwrap(), "crash-20261204T123456Z.txt");
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains("thread: worker") && text.contains("oops") && text.contains("frame 0"));
}
