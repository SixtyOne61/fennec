use super::*;
use fennec_files::ProjectFiles;
use std::fs;
use std::sync::Arc;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(20);

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn open(root: &Path, db: &Path) -> Index {
    open_with(root, db, IndexOptions::default())
}

fn open_with(root: &Path, db: &Path, options: IndexOptions) -> Index {
    let files = Arc::new(ProjectFiles::new(root, &[], &[]));
    let index = Index::open(files, db, options, |_| {}).expect("open");
    assert!(index.wait_until_ready(WAIT), "index never became ready");
    index
}

/// Polls `f` until it is true (the watcher is asynchronous).
fn eventually(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("timed out waiting for: {what}");
}

fn names(index: &Index, file: &str) -> Vec<String> {
    index
        .symbols_in_file(file)
        .iter()
        .map(|s| s.qualified_name.clone())
        .collect()
}

struct Project {
    dir: tempfile::TempDir,
    db: PathBuf,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Game");
        write(
            &root,
            "Source/Game/Public/Hero.h",
            "#pragma once\n#include \"Core.h\"\nUCLASS()\nclass GAME_API AHero : public AActor\n{\n\tGENERATED_BODY()\npublic:\n\tvoid Jump();\n};\n",
        );
        write(
            &root,
            "Source/Game/Private/Hero.cpp",
            "#include \"Hero.h\"\nvoid AHero::Jump() {}\n",
        );
        write(&root, "Source/Game/Public/Core.h", "struct FCore {};\n");
        write(&root, "README.md", "not C++\n");
        let db = dir.path().join("index").join("game.db");
        Self { dir, db }
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("Game")
    }
}

#[test]
fn a_new_project_is_indexed_in_the_background() {
    let p = Project::new();
    let index = open(&p.root(), &p.db);

    assert_eq!(
        names(&index, "Source/Game/Public/Hero.h"),
        ["AHero", "AHero::Jump"]
    );
    let jump = index.symbols_named("Jump");
    assert_eq!(jump.len(), 2);
    assert_eq!(
        jump.iter()
            .map(|h| (h.file.as_str(), h.symbol.is_definition))
            .collect::<Vec<_>>(),
        [
            ("Source/Game/Private/Hero.cpp", true),
            ("Source/Game/Public/Hero.h", false)
        ]
    );
    let inc = index.includes_of_file("Source/Game/Public/Hero.h");
    assert_eq!(inc.len(), 1);
    assert_eq!(inc[0].path, "Core.h");

    let s = index.status();
    assert_eq!(s.state, IndexState::Ready);
    assert_eq!(s.files, 3, "the README is not C++");
    assert!(s.symbols >= 4);
}

#[test]
fn excluded_folders_are_not_indexed() {
    let p = Project::new();
    write(
        &p.root(),
        "Intermediate/Gen/Generated.h",
        "struct FGenerated {};\n",
    );
    write(&p.root(), "Binaries/Win64/Dll.h", "struct FDll {};\n");
    let index = open(&p.root(), &p.db);
    assert!(index.symbols_named("FGenerated").is_empty());
    assert!(index.symbols_named("FDll").is_empty());
    assert_eq!(index.status().files, 3);
}

#[test]
fn a_reopened_index_only_parses_what_changed() {
    let p = Project::new();
    drop(open(&p.root(), &p.db));

    // Nothing changed: nothing parsed.
    let index = open(&p.root(), &p.db);
    assert_eq!(index.status().files, 3);
    assert_eq!(index.parsed_in_last_run(), 0);
    drop(index);

    // One file edited, one added, one deleted while Fennec was closed.
    std::thread::sleep(Duration::from_millis(30));
    write(
        &p.root(),
        "Source/Game/Public/Core.h",
        "struct FCore {};\nstruct FMore {};\n",
    );
    write(
        &p.root(),
        "Source/Game/Public/New.h",
        "enum class ENew { A };\n",
    );
    fs::remove_file(p.root().join("Source/Game/Private/Hero.cpp")).unwrap();

    let index = open(&p.root(), &p.db);
    assert_eq!(index.parsed_in_last_run(), 2);
    assert_eq!(
        names(&index, "Source/Game/Public/Core.h"),
        ["FCore", "FMore"]
    );
    assert_eq!(
        names(&index, "Source/Game/Public/New.h"),
        ["ENew", "ENew::A"]
    );
    assert!(names(&index, "Source/Game/Private/Hero.cpp").is_empty());
    assert_eq!(index.status().files, 3);
    // The deleted file's symbols are gone, not just hidden.
    assert_eq!(index.symbols_named("Jump").len(), 1);
}

#[test]
fn the_index_follows_the_watcher() {
    let p = Project::new();
    let index = open(&p.root(), &p.db);

    write(
        &p.root(),
        "Source/Game/Public/Later.h",
        "class ALater {};\n",
    );
    eventually("created file", || !index.symbols_named("ALater").is_empty());

    std::thread::sleep(Duration::from_millis(30));
    write(
        &p.root(),
        "Source/Game/Public/Later.h",
        "class ALater {};\nclass ALater2 {};\n",
    );
    eventually("edited file", || !index.symbols_named("ALater2").is_empty());

    fs::remove_file(p.root().join("Source/Game/Public/Later.h")).unwrap();
    eventually("deleted file", || index.symbols_named("ALater").is_empty());
    assert!(index.symbols_named("ALater2").is_empty());
}

#[test]
fn a_deleted_folder_takes_its_files_with_it() {
    let p = Project::new();
    let index = open(&p.root(), &p.db);
    assert!(!index.symbols_named("AHero").is_empty());

    fs::remove_dir_all(p.root().join("Source")).unwrap();
    eventually("deleted folder", || index.symbols_named("AHero").is_empty());
    eventually("no files left", || {
        index.wait_until_ready(WAIT) && index.status().files == 0
    });
}

#[test]
fn a_database_with_another_schema_is_rebuilt() {
    let p = Project::new();
    fs::create_dir_all(p.db.parent().unwrap()).unwrap();
    {
        let old = rusqlite::Connection::open(&p.db).unwrap();
        old.execute_batch(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO meta VALUES ('schema_version', '0');
             CREATE TABLE files (id INTEGER, junk TEXT);",
        )
        .unwrap();
    }
    let index = open(&p.root(), &p.db);
    assert_eq!(index.status().files, 3);
    assert_eq!(index.symbols_named("AHero").len(), 1);
}

#[test]
fn a_corrupt_database_is_rebuilt() {
    let p = Project::new();
    fs::create_dir_all(p.db.parent().unwrap()).unwrap();
    fs::write(&p.db, "this is not a sqlite database, not even close.....").unwrap();
    let index = open(&p.root(), &p.db);
    assert_eq!(index.status().files, 3);
}

#[test]
fn rebuild_indexes_everything_again() {
    let p = Project::new();
    let index = open(&p.root(), &p.db);
    let before = index.status();

    index.rebuild();
    assert!(index.wait_until_ready(WAIT));
    assert_eq!(index.parsed_in_last_run(), 3);
    let after = index.status();
    assert_eq!((after.files, after.symbols), (before.files, before.symbols));
    assert_eq!(index.symbols_named("Jump").len(), 2);
}

#[test]
fn parsing_waits_while_paused() {
    let p = Project::new();
    let index = open(&p.root(), &p.db);

    index.set_paused(true);
    write(
        &p.root(),
        "Source/Game/Public/Paused.h",
        "class APaused {};\n",
    );
    eventually("paused state", || {
        index.status().state == IndexState::Paused
    });
    std::thread::sleep(Duration::from_millis(400));
    assert!(
        index.symbols_named("APaused").is_empty(),
        "parsed while paused"
    );
    assert_eq!(index.status().state, IndexState::Paused);

    index.set_paused(false);
    eventually("resumed", || !index.symbols_named("APaused").is_empty());
    assert!(index.wait_until_ready(WAIT));
    assert_eq!(index.status().state, IndexState::Ready);
}

#[test]
fn progress_is_reported_and_ends_ready() {
    let p = Project::new();
    for i in 0..40 {
        write(
            &p.root(),
            &format!("Source/Many/F{i}.h"),
            &format!("class AMany{i} {{}};\n"),
        );
    }
    let seen = Arc::new(Mutex::new(Vec::new()));
    let files = Arc::new(ProjectFiles::new(p.root(), &[], &[]));
    let index = {
        let seen = seen.clone();
        Index::open(files, &p.db, IndexOptions::default(), move |s| {
            lock(&seen).push(s.clone());
        })
        .unwrap()
    };
    assert!(index.wait_until_ready(WAIT));
    drop(index);
    let seen = lock(&seen);
    assert!(
        seen.iter()
            .any(|s| s.state == IndexState::Indexing && s.total == 43)
    );
    let last = seen.last().unwrap();
    assert_eq!(last.state, IndexState::Ready);
    assert_eq!(last.files, 43);
}

#[test]
fn lookups_work_while_the_index_is_still_writing() {
    let p = Project::new();
    for i in 0..300 {
        write(
            &p.root(),
            &format!("Source/Many/F{i}.h"),
            &format!("class AMany{i} {{ void M(); }};\n"),
        );
    }
    let files = Arc::new(ProjectFiles::new(p.root(), &[], &[]));
    let index = Index::open(
        files,
        &p.db,
        IndexOptions {
            threads: 1,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    // Queries never fail or block for long, whatever the stage.
    let mut seen_partial = false;
    while index.status().state != IndexState::Ready {
        let n = index.symbols_named("M").len();
        seen_partial |= n > 0 && n < 300;
    }
    assert!(index.wait_until_ready(WAIT));
    assert_eq!(index.symbols_named("M").len(), 300);
    // Not asserted: on a fast machine the whole run can fit between two polls.
    let _ = seen_partial;
}

#[test]
fn extra_macros_apply_to_new_files() {
    let p = Project::new();
    write(
        &p.root(),
        "Source/Game/Public/Custom.h",
        "class MYEXPORT ACustom { MY_BODY(ACustom) int x; };\n",
    );
    let options = IndexOptions {
        threads: 1,
        extra_macros: vec!["MYEXPORT".into(), "MY_BODY".into()],
        ..Default::default()
    };
    let index = open_with(&p.root(), &p.db, options);
    assert_eq!(
        names(&index, "Source/Game/Public/Custom.h"),
        ["ACustom", "ACustom::x"]
    );
}

#[test]
fn big_generated_files_are_recorded_without_symbols() {
    let p = Project::new();
    let mut big = String::from("class ABig {};\n");
    big.push_str(&"// padding\n".repeat(400_000));
    assert!(big.len() as u64 > MAX_SOURCE);
    write(&p.root(), "Source/Game/Public/Big.h", &big);
    let index = open(&p.root(), &p.db);
    assert!(index.symbols_named("ABig").is_empty());
    assert_eq!(index.status().files, 4);
    // Recorded, so it is not read again next time.
    drop(index);
    let index = open(&p.root(), &p.db);
    assert_eq!(index.parsed_in_last_run(), 0);
}

#[test]
fn csharp_files_are_indexed_next_to_cpp_ones() {
    let p = Project::new();
    write(
        &p.root(),
        "Source/Game/Game.Build.cs",
        "public class Game : ModuleRules { public Game(ReadOnlyTargetRules t) : base(t) { } }\n",
    );
    write(
        &p.root(),
        "Tools/Util.cs",
        "namespace Tools { class Util { } }\n",
    );
    // .NET output folders are excluded like Unreal's.
    write(&p.root(), "obj/Debug/Gen.cs", "class Generated { }\n");
    write(&p.root(), "bin/Debug/Gen2.cs", "class Generated2 { }\n");
    let index = open(&p.root(), &p.db);

    assert_eq!(
        names(&index, "Source/Game/Game.Build.cs"),
        ["Game", "Game.Game"]
    );
    assert_eq!(names(&index, "Tools/Util.cs"), ["Tools", "Tools.Util"]);
    assert!(index.symbols_named("Generated").is_empty());
    assert!(index.symbols_named("Generated2").is_empty());
    // C++ is untouched, and C# files have no includes.
    assert_eq!(
        names(&index, "Source/Game/Public/Hero.h"),
        ["AHero", "AHero::Jump"]
    );
    assert!(index.includes_of_file("Tools/Util.cs").is_empty());
    assert_eq!(index.status().files, 5);
}

#[test]
fn a_csharp_file_changed_while_open_is_reindexed() {
    let p = Project::new();
    let index = open(&p.root(), &p.db);
    write(&p.root(), "Tools/New.cs", "class Fresh { }\n");
    eventually("the new C# file is indexed", || {
        !index.symbols_named("Fresh").is_empty()
    });
    std::fs::remove_file(p.root().join("Tools/New.cs")).unwrap();
    eventually("the removed C# file is gone", || {
        index.symbols_named("Fresh").is_empty()
    });
}

/// An Unreal-shaped project: code in `Source/` and a plugin, and C++-looking
/// files where no Unreal code lives.
fn unreal_project() -> Project {
    let p = Project::new();
    let root = p.root();
    write(&root, "Game.uproject", "{}\n");
    write(
        &root,
        "Plugins/X/Source/X/Public/Plug.h",
        "class UPlug {};\n",
    );
    write(&root, "Plugins/X/X.Build.cs", "class XBuild { }\n");
    write(
        &root,
        "Plugins/X/Content/fake.h",
        "class UFakeContent {};\n",
    );
    write(
        &root,
        "Plugins/X/Resources/res.h",
        "class UFakeResource {};\n",
    );
    write(
        &root,
        "Plugins/Group/Y/Content/deep.h",
        "class UFakeDeep {};\n",
    );
    write(&root, "Content/fake.cpp", "class UFakeRoot {};\n");
    write(&root, "Tools/Util.cs", "class Util { }\n");
    // User exclusions still apply inside the roots.
    write(&root, "Source/.gitignore", "Ignored/\n");
    write(&root, "Source/Ignored/Skip.h", "class UIgnored {};\n");
    p
}

fn open_unreal(root: &Path, db: &Path) -> Index {
    let options = IndexOptions {
        code_roots: Some(unreal_code_roots(root)),
        ..Default::default()
    };
    open_with(root, db, options)
}

const OUTSIDE_THE_ROOTS: [&str; 6] = [
    "UFakeContent",
    "UFakeResource",
    "UFakeDeep",
    "UFakeRoot",
    "Util",
    "UIgnored",
];

#[test]
fn an_unreal_index_walks_only_the_code_roots() {
    let p = unreal_project();
    let index = open_unreal(&p.root(), &p.db);
    assert_eq!(index.symbols_named("UPlug").len(), 1);
    assert_eq!(index.symbols_named("XBuild").len(), 1);
    assert_eq!(index.symbols_named("AHero").len(), 1);
    for name in OUTSIDE_THE_ROOTS {
        assert!(index.symbols_named(name).is_empty(), "{name}");
    }
    assert_eq!(index.status().files, 5);
}

#[test]
fn other_projects_keep_the_whole_walk() {
    let p = unreal_project();
    let index = open(&p.root(), &p.db);
    for name in &OUTSIDE_THE_ROOTS[..5] {
        assert_eq!(index.symbols_named(name).len(), 1, "{name}");
    }
    assert!(index.symbols_named("UIgnored").is_empty());
    assert_eq!(index.status().files, 10);
}

#[test]
fn watcher_changes_outside_the_code_roots_are_ignored() {
    let p = unreal_project();
    let root = p.root();
    let index = open_unreal(&root, &p.db);
    write(&root, "Content/Later.h", "class ULaterContent {};\n");
    write(
        &root,
        "Plugins/X/Content/Later.h",
        "class ULaterPlugin {};\n",
    );
    write(&root, "Tools/Later.cs", "class LaterTool { }\n");
    write(
        &root,
        "Plugins/X/Source/X/Later.cpp",
        "class ULaterCode {};\n",
    );
    eventually("the code file is indexed", || {
        !index.symbols_named("ULaterCode").is_empty()
    });
    assert!(index.wait_until_ready(WAIT));
    for name in ["ULaterContent", "ULaterPlugin", "LaterTool"] {
        assert!(index.symbols_named(name).is_empty(), "{name}");
    }
    assert_eq!(index.status().files, 6);
}

#[test]
fn an_index_built_with_the_whole_walk_drops_the_files_outside_the_roots() {
    let p = unreal_project();
    drop(open(&p.root(), &p.db));
    let index = open_unreal(&p.root(), &p.db);
    // Kept as they were: nothing parsed again.
    assert_eq!(index.parsed_in_last_run(), 0);
    assert_eq!(index.symbols_named("UPlug").len(), 1);
    for name in OUTSIDE_THE_ROOTS {
        assert!(index.symbols_named(name).is_empty(), "{name}");
    }
    assert_eq!(index.status().files, 5);
}

#[test]
fn code_roots_are_matched_without_case() {
    let p = unreal_project();
    let index = open_unreal(&p.root(), &p.db);
    let inner = &index.inner;
    assert!(inner.in_code_roots("source/Game/A.h"));
    assert!(inner.in_code_roots("PLUGINS/X/Source/A.h"));
    assert!(!inner.in_code_roots("Plugins/X/content/A.h"));
    assert!(!inner.in_code_roots("Plugins/A/B/Resources/C/A.h"));
    assert!(!inner.in_code_roots("SourceCode/A.h"));
    assert!(!inner.in_code_roots("Source"));
    assert!(!inner.in_code_roots("Content/A.h"));
}
