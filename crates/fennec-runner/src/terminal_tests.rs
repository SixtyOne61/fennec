use super::*;
use std::fs;

fn touch(p: &Path) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, b"").unwrap();
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn extensions_follow_pathext_and_keep_startable_ones_only() {
    assert_eq!(program_extensions(None), [".com", ".exe", ".bat", ".cmd"]);
    assert_eq!(
        program_extensions(Some(OsStr::new(".EXE;.JS;.CMD;.PS1;.VBS;.BAT"))),
        [".exe", ".cmd", ".bat"]
    );
    assert_eq!(
        program_extensions(Some(OsStr::new(".PS1"))),
        [".com", ".exe", ".bat", ".cmd"],
        "nothing startable listed: the defaults"
    );
}

#[test]
fn resolves_npm_shims_and_skips_the_extensionless_script() {
    let t = tempfile::tempdir().unwrap();
    let npm = t.path().join("npm");
    let bin = t.path().join("bin");
    for f in ["claude", "claude.cmd", "claude.ps1"] {
        touch(&npm.join(f));
    }
    touch(&bin.join("agent.exe"));
    touch(&bin.join("agent.cmd"));
    let path = std::env::join_paths([&bin, &npm]).unwrap();
    let find = |name: &str| resolve_program(name, t.path(), Some(&path), None);
    assert_eq!(find("claude"), Some(npm.join("claude.cmd")));
    assert_eq!(find("agent"), Some(bin.join("agent.exe")), "PATHEXT order");
    assert_eq!(find("agent.cmd"), Some(bin.join("agent.cmd")));
    assert_eq!(find("missing"), None);
    assert_eq!(find("claude.ps1"), None, "not startable without a shell");
    assert_eq!(resolve_program("claude", t.path(), None, None), None);
}

#[test]
fn a_name_with_a_folder_is_relative_to_the_root() {
    let t = tempfile::tempdir().unwrap();
    touch(&t.path().join("tools").join("my agent.bat"));
    let elsewhere = tempfile::tempdir().unwrap();
    let path = std::env::join_paths([elsewhere.path()]).unwrap();
    assert_eq!(
        resolve_program(r"tools\my agent", t.path(), Some(&path), None),
        Some(t.path().join("tools").join("my agent.bat"))
    );
    let abs = t.path().join("tools").join("my agent.bat");
    assert_eq!(
        resolve_program(&abs.to_string_lossy(), elsewhere.path(), None, None),
        Some(abs.clone())
    );
}

#[test]
fn only_plain_characters_survive_reparsing() {
    for ok in [
        r"C:\Users\Me\AppData\Local\Temp\fennec\context-0123abcd-19a2b3c4d5e-0.md",
        r"Read C:\Temp\fennec\context-1.md and help me with it.",
        r"D:\Jeux vidéo\Mon Projet [UE5] {v2} #3 ~old 'x' $y +z @w",
        r"C:\",
        "--flag",
        "42",
    ] {
        assert!(survives_reparsing(ok), "{ok}");
    }
    for bad in [
        "",
        "a;b",
        "a&b",
        "a|b",
        "a%PATH%b",
        "a^b",
        "a\"b",
        "a(b)",
        "a!b",
        "a<b",
        "a>b",
        "a,b",
        "a=b",
        "a`b",
        "a\nb",
        "a\rb",
        "a\tb",
        r"C:\My Game\",
    ] {
        assert!(!survives_reparsing(bad), "{bad:?}");
    }
}

#[test]
fn plain_values_go_through_windows_terminal_at_the_root() {
    let wt = Path::new(r"C:\Users\Me\AppData\Local\Microsoft\WindowsApps\wt.exe");
    let program = Path::new(r"C:\Users\Me\AppData\Roaming\npm\claude.cmd");
    let root = Path::new(r"D:\My Game");
    let args = strings(&[r"Read C:\Temp\fennec\context-1.md and help me with it."]);
    assert_eq!(
        plan(program, &args, root, Some(wt)).unwrap(),
        TerminalLaunch {
            program: wt.to_path_buf(),
            args: strings(&[
                "-d",
                r"D:\My Game",
                r"C:\Users\Me\AppData\Roaming\npm\claude.cmd",
                r"Read C:\Temp\fennec\context-1.md and help me with it.",
            ]),
            cwd: root.to_path_buf(),
            new_console: false,
        }
    );
}

#[test]
fn anything_else_opens_a_new_console_with_the_arguments_untouched() {
    let wt = Path::new(r"C:\wt.exe");
    let exe = Path::new(r"C:\Tools\agent.exe");
    let plain = Path::new(r"D:\Game");
    let console = |program: &Path, args: &[String], root: &Path| TerminalLaunch {
        program: program.to_path_buf(),
        args: args.to_vec(),
        cwd: root.to_path_buf(),
        new_console: true,
    };
    let ok = strings(&["--context", r"C:\Temp\context.md"]);
    // A root from the user's disk: `;` would start a second wt command,
    // `&`, `%`, `^` mean something to cmd.exe.
    for root in [
        r"D:\R&D",
        r"D:\a;new-tab calc",
        r"D:\100%",
        r"D:\x^y",
        r"D:\(old)",
    ] {
        let root = Path::new(root);
        assert_eq!(
            plan(exe, &ok, root, Some(wt)).unwrap(),
            console(exe, &ok, root)
        );
    }
    let hostile = strings(&["a\" & calc & \"", "b | calc", "%COMSPEC%", "^&", "x\ny"]);
    for arg in &hostile {
        let args = vec!["--x".to_string(), arg.clone()];
        assert_eq!(
            plan(exe, &args, plain, Some(wt)).unwrap(),
            console(exe, &args, plain)
        );
    }
    let batch = Path::new(r"C:\Program Files\agent\agent.cmd");
    assert_eq!(
        plan(batch, &ok, plain, Some(wt)).unwrap(),
        console(batch, &ok, plain),
        "cmd.exe drops the quotes of a batch path with a space"
    );
    assert_eq!(
        plan(exe, &ok, plain, None).unwrap(),
        console(exe, &ok, plain),
        "no Windows Terminal"
    );
}

#[test]
fn an_empty_or_unknown_command_is_refused_before_anything_starts() {
    let t = tempfile::tempdir().unwrap();
    assert!(matches!(
        open_in_terminal(&[], t.path()),
        Err(TerminalError::Empty)
    ));
    assert!(matches!(
        open_in_terminal(&strings(&["fennec-no-such-agent-4f2a"]), t.path()),
        Err(TerminalError::NotFound(n)) if n == "fennec-no-such-agent-4f2a"
    ));
}

#[test]
fn a_batch_path_with_a_percent_sign_or_a_caret_is_refused() {
    for batch in [r"C:\Users\100%\npm\claude.cmd", r"C:\x ^y\claude.cmd"] {
        assert!(matches!(
            plan(Path::new(batch), &[], Path::new(r"D:\Game"), None),
            Err(TerminalError::UnsafeBatchPath(_))
        ));
    }
    // Arguments and the root may hold `%`: they are escaped, or not on the
    // command line at all.
    let exe = Path::new(r"C:\Users\100%\agent.exe");
    assert!(plan(exe, &strings(&["%PATH%"]), Path::new(r"D:\100%"), None).is_ok());
}

/// The console path for real, with a `.cmd` program in a folder full of
/// characters `cmd.exe` reads, a root full of them too, and arguments that
/// would run commands if anything on the way were a shell: nothing runs,
/// and each argument is written back by the batch file. (`CREATE_NO_WINDOW`
/// instead of a new console, so the test opens no window; the command line
/// is the same.)
#[cfg(windows)]
#[test]
fn hostile_paths_and_arguments_do_not_reach_a_shell() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let t = tempfile::tempdir().unwrap();
    let bin = t.path().join("x & y (1) ;'!");
    let root = t.path().join("R&D %PATH% ^z (1) ;'!");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&root).unwrap();
    let program = bin.join("agent.cmd");
    // `%~dp0` is the batch file's folder; `echo(` prints even empty text.
    fs::write(&program, "@echo off\r\n> \"%~dp0args.txt\" echo(%*\r\n").unwrap();
    let context = root.join("context-1.md").to_string_lossy().into_owned();
    let args = strings(&[
        "a & echo pwned> pwned1.txt",
        "b | echo pwned> pwned2.txt",
        "c\" & echo pwned> pwned3.txt & \"",
        "%COMSPEC% %~dp0 ^& !x! ^",
        &context,
    ]);
    let launch = plan(&program, &args, &root, Some(Path::new(r"C:\wt.exe"))).unwrap();
    assert!(launch.new_console);
    let out = command(&launch)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    for n in 1..=3 {
        for dir in [&bin, &root] {
            assert!(!dir.join(format!("pwned{n}.txt")).exists(), "pwned{n}");
        }
    }
    let written = fs::read_to_string(bin.join("args.txt")).unwrap();
    for a in [
        "a & echo pwned> pwned1.txt",
        "b | echo pwned> pwned2.txt",
        "%COMSPEC% %~dp0 ^& !x! ^",
        &context,
    ] {
        assert!(written.contains(a), "{a} not in {written}");
    }

    // A newline cannot be passed to a batch file safely: refused, not run.
    let newline = strings(&["line 1\n& echo pwned> pwned4.txt"]);
    let launch = plan(&program, &newline, &root, None).unwrap();
    assert!(
        command(&launch)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_err()
    );
    assert!(!root.join("pwned4.txt").exists());
}
