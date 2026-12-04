use super::*;
use fennec_ai::explain::TargetKind;
use fennec_settings::{AgentPreset, ExternalAgent};
use std::fs;

/// Everything a shell or a terminal would read, and a fence of its own.
const HOSTILE: &str = "a \"quoted\" & b | c % d %PATH% ^ e\n\
    `{contextFile}` ; f ``` g\r\n12: if (x && y || z) { return \"%~dp0\"; }\n";

fn context(text: &str, truncated: bool) -> Context {
    Context {
        kind: TargetKind::Error,
        title: "error C2065: 'x': undeclared identifier".into(),
        text: text.into(),
        truncated,
    }
}

fn header<'a>(root: &'a Path, engine: Option<&'a Path>) -> Header<'a> {
    Header {
        project: "Lyra",
        root,
        engine_root: engine,
        version: "0.8.0",
    }
}

#[test]
fn the_fence_is_longer_than_any_backtick_run() {
    assert_eq!(fence("no ticks"), "```");
    assert_eq!(fence("a `b` ``c``"), "```");
    assert_eq!(fence("x ``` y"), "````");
    assert_eq!(fence("`````"), "``````");
}

#[test]
fn the_markdown_has_a_short_header_then_the_context_verbatim() {
    let root = Path::new(r"D:\Lyra");
    let engine = Path::new(r"C:\UE_5.4");
    let md = context_markdown(&header(root, Some(engine)), &context(HOSTILE, true));
    assert!(md.starts_with("# Fennec context\n\n- Project: Lyra (D:\\Lyra)\n"));
    assert!(md.contains("- Target: error: error C2065: 'x': undeclared identifier\n"));
    assert!(md.contains("- Fennec 0.8.0\n"));
    assert!(md.contains("`Engine/...` paths to C:\\UE_5.4"));
    assert!(md.contains("- The context was shortened to fit the limit.\n"));
    assert!(md.contains(&format!("\n````text\n{}\n````\n", HOSTILE.trim_end())));

    let md = context_markdown(&header(root, None), &context("x", false));
    assert!(!md.contains("Engine/"));
    assert!(!md.contains("shortened"));
    assert!(md.ends_with("\n```text\nx\n```\n"));
}

#[test]
fn file_names_carry_the_project() {
    let a = Path::new(r"D:\Lyra");
    let name = context_file_name(a, 0x19a2b3c4d5e, 3);
    assert_eq!(
        name,
        format!("context-{}-19a2b3c4d5e-3.md", fennec_index::path_hash(a))
    );
    assert!(is_context_file(&name));
    assert_eq!(
        context_file_name(Path::new(r"d:/lyra/"), 0x19a2b3c4d5e, 3),
        name,
        "same project, however it is written"
    );
    assert_ne!(
        context_file_name(Path::new(r"D:\Other"), 0, 0)[..25],
        name[..25]
    );
    // Only hex digits, dashes and the extension: nothing to quote.
    assert!(
        name.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-.".contains(c))
    );
}

#[test]
fn a_project_closing_deletes_its_files_only() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("fennec");
    let lyra = Path::new(r"D:\Lyra");
    let other = Path::new(r"D:\Other");
    let a1 = write_context(&dir, lyra, "a1").unwrap();
    let a2 = write_context(&dir, lyra, "a2").unwrap();
    let b = write_context(&dir, other, "b").unwrap();
    assert_ne!(a1, a2, "two hand-offs in the same millisecond");
    assert_eq!(fs::read_to_string(&a2).unwrap(), "a2");
    fs::write(dir.join("notes.txt"), "keep").unwrap();
    fs::write(dir.join("context-notes.txt"), "keep").unwrap();

    assert_eq!(remove_project_files(&dir, lyra), 2);
    assert!(!a1.exists() && !a2.exists());
    assert!(b.exists());
    assert!(dir.join("notes.txt").exists());
    assert!(dir.join("context-notes.txt").exists());
    assert_eq!(remove_project_files(&t.path().join("missing"), lyra), 0);
}

#[test]
fn startup_deletes_files_older_than_a_day() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    let root = Path::new(r"D:\Lyra");
    let old = write_context(dir, root, "old").unwrap();
    let new = write_context(dir, root, "new").unwrap();
    let not_ours = dir.join("old.md");
    fs::write(&not_ours, "x").unwrap();
    let day_ago = SystemTime::now() - MAX_AGE - Duration::from_secs(60);
    for p in [&old, &not_ours] {
        fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(day_ago)
            .unwrap();
    }
    assert_eq!(remove_old_files(dir, MAX_AGE, SystemTime::now()), 1);
    assert!(!old.exists());
    assert!(new.exists());
    assert!(not_ours.exists());
}

#[test]
fn files_resolve_in_the_project_then_the_engine() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("Game");
    let engine = t.path().join("UE");
    fs::create_dir_all(root.join("Source")).unwrap();
    fs::create_dir_all(engine.join("Engine").join("Source")).unwrap();
    fs::write(root.join("Source").join("A.cpp"), "").unwrap();
    fs::write(engine.join("Engine").join("Source").join("B.h"), "").unwrap();
    fs::write(t.path().join("secret.txt"), "").unwrap();

    assert_eq!(
        absolute_file(&root, Some(&engine), "Source/A.cpp"),
        Some(root.join("Source").join("A.cpp"))
    );
    assert_eq!(
        absolute_file(&root, Some(&engine), "Engine/Source/B.h"),
        Some(engine.join("Engine").join("Source").join("B.h"))
    );
    assert_eq!(absolute_file(&root, None, "Engine/Source/B.h"), None);
    assert_eq!(absolute_file(&root, None, "../secret.txt"), None);
    assert_eq!(absolute_file(&root, None, "Source/Missing.cpp"), None);

    let sel = Target::Selection {
        file: "Source/A.cpp".into(),
        start_line: 12,
        end_line: 20,
    };
    assert_eq!(
        file_and_line(&root, None, &sel, None),
        (Some(root.join("Source").join("A.cpp")), Some(12))
    );
    let file = Target::File {
        file: "Source/A.cpp".into(),
    };
    assert_eq!(file_and_line(&root, None, &file, None).1, Some(1));
    let error = Target::Error {
        message: "boom".into(),
    };
    assert_eq!(file_and_line(&root, None, &error, None), (None, None));
    let at = ErrorLocation {
        file: root.join("Source").join("A.cpp"),
        line: 7,
    };
    assert_eq!(
        file_and_line(&root, None, &error, Some(&at)),
        (Some(root.join("Source").join("A.cpp")), Some(7))
    );
    let gone = ErrorLocation {
        file: root.join("Gone.cpp"),
        line: 7,
    };
    assert_eq!(
        file_and_line(&root, None, &error, Some(&gone)),
        (None, None),
        "a line without its file is dropped"
    );
}

/// The whole chain with a hostile context and a hostile root: the context
/// only ever reaches the file; the command line holds the preset's words
/// and the file's path, and a root that a terminal would read differently
/// sends the launch to a plain new console.
#[test]
fn a_hostile_context_never_reaches_the_command_line() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("fennec");
    let root = PathBuf::from("D:\\R&D %PATH% ^x");
    let md = context_markdown(&header(&root, None), &context(HOSTILE, false));
    let file = write_context(&dir, &root, &md).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), md);
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains(HOSTILE.trim_end())
    );

    let agent = ExternalAgent {
        preset: AgentPreset::Claude,
        command: String::new(),
    };
    let argv = agent_command(
        &agent,
        &AgentValues {
            context_file: &file,
            root: &root,
            file: None,
            line: None,
        },
    )
    .unwrap();
    assert_eq!(
        argv,
        vec![
            "claude".to_string(),
            format!("Read {} and help me with it.", file.display())
        ]
    );
    for c in ['"', '&', '|', '^', '`', '\n', '\r', ';'] {
        assert!(!argv.iter().any(|a| a.contains(c)), "{c:?} in {argv:?}");
    }

    let program = Path::new(r"C:\Users\Me\AppData\Roaming\npm\claude.cmd");
    let wt = Path::new(r"C:\Users\Me\AppData\Local\Microsoft\WindowsApps\wt.exe");
    let launch = fennec_runner::terminal::plan(program, &argv[1..], &root, Some(wt)).unwrap();
    assert!(launch.new_console, "the root holds & % ^");
    assert_eq!(launch.program, program);
    assert_eq!(launch.args, argv[1..]);
    assert_eq!(launch.cwd, root);

    let plain_root = Path::new(r"D:\Lyra");
    let launch = fennec_runner::terminal::plan(program, &argv[1..], plain_root, Some(wt)).unwrap();
    if fennec_runner::terminal::survives_reparsing(&argv[1]) {
        assert_eq!(launch.program, wt);
        assert_eq!(launch.args[..2], ["-d", r"D:\Lyra"]);
        assert_eq!(launch.args[3..], argv[1..]);
    } else {
        // An unusual %TEMP% (with `&`, `%`...): a new console instead.
        assert!(launch.new_console);
    }
}

#[test]
fn a_question_is_not_handed_off() {
    let question = ExplainTarget::Question {
        text: "where is the save game written?".into(),
    };
    assert!(to_target(question).is_err());
    let error = ExplainTarget::Error {
        message: "boom".into(),
    };
    assert!(matches!(to_target(error), Ok(Target::Error { .. })));
}
