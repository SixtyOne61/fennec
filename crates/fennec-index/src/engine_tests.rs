use super::*;
use crate::{DefinitionQuery, store};
use std::time::Duration;
use tempfile::TempDir;

const WAIT: Duration = Duration::from_secs(20);

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A small engine tree: public headers, and files that must be left out.
fn fake_engine() -> TempDir {
    let t = TempDir::new().unwrap();
    let r = t.path();
    write(
        r,
        "Engine/Build/Build.version",
        r#"{"MajorVersion":5,"MinorVersion":7,"BranchName":"++UE5+Release-5.7"}"#,
    );
    write(
        r,
        "Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h",
        "class AActor { public: void Destroy(); };\n",
    );
    write(
        r,
        "Engine/Source/Runtime/Core/Public/Misc/Guid.h",
        "struct FGuid { int A; };\n#include \"Containers/Array.h\"\n",
    );
    write(
        r,
        "Engine/Source/Runtime/Core/Public/Containers/Array.h",
        "template<typename T> class TArray {};\n",
    );
    write(
        r,
        "Engine/Source/Runtime/Core/Private/Hidden.cpp",
        "class FHidden {};\n",
    );
    write(
        r,
        "Engine/Source/Runtime/Core/Public/Internal/Odd.h",
        "class FOdd {};\n",
    );
    write(
        r,
        "Engine/Source/ThirdParty/Zlib/Public/zlib.h",
        "class FZlib {};\n",
    );
    write(
        r,
        "Engine/Source/Runtime/Core/Public/ThirdParty/Vendor.h",
        "class FVendor {};\n",
    );
    write(
        r,
        "Engine/Source/Developer/Tool/Tool.cpp",
        "class FTool {};\n",
    );
    write(
        r,
        "Engine/Plugins/Runtime/Foo/Source/Foo/Public/Foo.h",
        "class FFoo {};\n",
    );
    write(
        r,
        "Engine/Plugins/Runtime/Foo/Content/Public/Data.h",
        "class FData {};\n",
    );
    write(r, "Engine/Binaries/Win64/Public/Bin.h", "class FBin {};\n");
    t
}

fn open_engine(root: &Path, db: &Path) -> Index {
    let index = Index::open_engine(root, db, IndexOptions::default(), |_| {}).expect("open");
    assert!(
        index.wait_until_ready(WAIT),
        "engine index never became ready"
    );
    index
}

fn open_project(root: &Path, db: &Path) -> Index {
    let files = Arc::new(ProjectFiles::new(root, &[], &[]));
    let index = Index::open(files, db, IndexOptions::default(), |_| {}).expect("open");
    assert!(
        index.wait_until_ready(WAIT),
        "project index never became ready"
    );
    index
}

#[test]
fn only_the_public_api_of_source_and_plugins_is_wanted() {
    assert!(is_engine_header(
        "Engine/Source/Runtime/Core/Public/Misc/Guid.h"
    ));
    assert!(is_engine_header(
        "Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h"
    ));
    assert!(is_engine_header(
        "Engine/Plugins/Runtime/Foo/Source/Foo/Public/Foo.h"
    ));
    assert!(is_engine_header("engine/source/runtime/core/public/guid.h"));
    assert!(!is_engine_header(
        "Engine/Source/Runtime/Core/Private/Hidden.cpp"
    ));
    assert!(!is_engine_header(
        "Engine/Source/Runtime/Core/Internal/Odd.h"
    ));
    assert!(!is_engine_header(
        "Engine/Source/ThirdParty/Zlib/Public/zlib.h"
    ));
    assert!(!is_engine_header(
        "Engine/Source/Runtime/Core/Public/ThirdParty/Vendor.h"
    ));
    assert!(!is_engine_header(
        "Engine/Plugins/Runtime/Foo/Content/Public/Data.h"
    ));
    assert!(!is_engine_header("Engine/Binaries/Win64/Public/Bin.h"));
    assert!(!is_engine_header("Engine/Extras/Public/X.h"));
    // A file directly in `Public` is fine; `Public` as a file name is not a folder.
    assert!(!is_engine_header("Engine/Source/Runtime/Core/Public"));
}

#[test]
fn the_scan_keeps_the_public_headers_only() {
    let engine = fake_engine();
    let mut found: Vec<String> = scan(engine.path(), &|| false)
        .into_iter()
        .map(|f| f.rel)
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            "Engine/Plugins/Runtime/Foo/Source/Foo/Public/Foo.h",
            "Engine/Source/Runtime/Core/Public/Containers/Array.h",
            "Engine/Source/Runtime/Core/Public/Internal/Odd.h",
            "Engine/Source/Runtime/Core/Public/Misc/Guid.h",
            "Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h",
        ]
    );
}

#[test]
fn the_engine_is_indexed_without_the_files_left_out() {
    let engine = fake_engine();
    let dbs = TempDir::new().unwrap();
    let index = open_engine(engine.path(), &dbs.path().join("engine.db"));
    assert_eq!(index.symbols_named("AActor").len(), 1);
    assert!(index.symbols_named("FHidden").is_empty());
    assert!(index.symbols_named("FZlib").is_empty());
    assert!(index.symbols_named("FData").is_empty());
    assert_eq!(index.symbols_named("FFoo").len(), 1);
    assert_eq!(index.status().files, 5);
}

#[test]
fn a_finished_engine_index_is_not_looked_at_again() {
    let engine = fake_engine();
    let dbs = TempDir::new().unwrap();
    let db = dbs.path().join("engine.db");
    drop(open_engine(engine.path(), &db));

    write(
        engine.path(),
        "Engine/Source/Runtime/Core/Public/New.h",
        "class FNew {};\n",
    );
    let again = open_engine(engine.path(), &db);
    assert_eq!(again.parsed_in_last_run(), 0);
    assert!(
        again.symbols_named("FNew").is_empty(),
        "the frozen index was scanned again"
    );
    assert!(!again.symbols_named("FGuid").is_empty());
}

#[test]
fn an_engine_index_that_was_emptied_is_made_again() {
    let engine = fake_engine();
    let dbs = TempDir::new().unwrap();
    let db = dbs.path().join("engine.db");
    drop(open_engine(engine.path(), &db));
    {
        // Empty tables and no `complete` marker: what an interrupted
        // first run leaves.
        let mut conn = store::open(&db).unwrap();
        store::clear(&mut conn).unwrap();
    }
    let again = open_engine(engine.path(), &db);
    assert_eq!(again.status().files, 5);
}

#[test]
fn a_new_engine_build_means_a_new_database() {
    let engine = fake_engine();
    let before = engine_database_name(engine.path());
    assert!(before.starts_with(&format!("engine-{}-", path_hash(engine.path()))));
    assert_eq!(before, engine_database_name(engine.path()));

    write(
        engine.path(),
        "Engine/Build/Build.version",
        r#"{"MajorVersion":5,"MinorVersion":7,"PatchVersion":1}"#,
    );
    let after = engine_database_name(engine.path());
    assert_ne!(before, after);
    // Same folder, so same prefix.
    assert_eq!(
        before[..before.rfind('-').unwrap()],
        after[..after.rfind('-').unwrap()]
    );
}

#[test]
fn whitespace_in_the_build_file_is_not_a_new_build() {
    let engine = fake_engine();
    write(
        engine.path(),
        "Engine/Build/Build.version",
        "{\n  \"MajorVersion\": 5,\n  \"MinorVersion\": 7\n}",
    );
    let a = engine_database_name(engine.path());
    write(
        engine.path(),
        "Engine/Build/Build.version",
        "{\r\n\t\"MajorVersion\": 5,\r\n\t\"MinorVersion\": 7\r\n}\r\n\r\n",
    );
    assert_eq!(a, engine_database_name(engine.path()));
}

#[test]
fn the_databases_of_older_builds_are_deleted() {
    let engine = fake_engine();
    let dbs = TempDir::new().unwrap();
    let current = dbs.path().join(engine_database_name(engine.path()));
    let prefix = format!("engine-{}-", path_hash(engine.path()));
    let old = dbs.path().join(format!("{prefix}0000000000000000.db"));
    let old_wal = dbs.path().join(format!("{prefix}0000000000000000.db-wal"));
    let other_engine = dbs
        .path()
        .join("engine-ffffffffffffffff-0000000000000000.db");
    let project = dbs.path().join("0123456789abcdef.db");
    for p in [&current, &old, &old_wal, &other_engine, &project] {
        std::fs::write(p, "x").unwrap();
    }
    forget_other_builds(engine.path(), dbs.path());
    assert!(current.exists());
    assert!(!old.exists());
    assert!(!old_wal.exists());
    assert!(
        other_engine.exists(),
        "another engine's database was deleted"
    );
    assert!(project.exists(), "a project database was deleted");
}

#[test]
fn the_database_is_in_the_index_folder() {
    let p = engine_database(Path::new(r"C:\UE")).expect("local dir");
    assert!(p.parent().unwrap().ends_with("Fennec/index"));
    assert!(
        p.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("engine-")
    );
}

struct World {
    _engine: TempDir,
    _project: TempDir,
    _dbs: TempDir,
    project: Index,
}

/// A project with its own `Destroy` and `AMine`, over the fake engine.
fn world() -> World {
    let engine = fake_engine();
    let project = TempDir::new().unwrap();
    write(
        project.path(),
        "Source/Game/Public/Mine.h",
        "#include \"GameFramework/Actor.h\"\nclass AMine : public AActor { public: void Destroy(); };\n",
    );
    write(
        project.path(),
        "Source/Game/Public/Guid.h",
        "struct FGuid { int B; };
",
    );
    write(
        project.path(),
        "Source/Game/Private/Mine.cpp",
        "#include \"Mine.h\"\nvoid AMine::Destroy() {}\n",
    );
    let dbs = TempDir::new().unwrap();
    let eng = Arc::new(open_engine(engine.path(), &dbs.path().join("engine.db")));
    let index = open_project(project.path(), &dbs.path().join("project.db"));
    index.set_engine(Some(eng));
    World {
        _engine: engine,
        _project: project,
        _dbs: dbs,
        project: index,
    }
}

#[test]
fn engine_symbols_come_after_the_projects_and_are_flagged() {
    let w = world();
    let hits = w.project.symbols_named("Destroy");
    let engine: Vec<bool> = hits.iter().map(|h| h.engine).collect();
    assert_eq!(engine.iter().filter(|e| **e).count(), 1);
    assert_eq!(engine.iter().filter(|e| !**e).count(), 2);
    let aactor = w.project.symbols_named("AActor");
    assert!(aactor.iter().all(|h| h.engine));
    assert!(
        aactor[0]
            .file
            .starts_with("Engine/Source/Runtime/Engine/Classes")
    );
}

#[test]
fn definitions_rank_the_project_before_the_engine() {
    let w = world();
    let found = w.project.definitions(&DefinitionQuery {
        file: "Source/Game/Private/Mine.cpp",
        name: "Destroy",
        qualifier: "",
    });
    assert!(!found.candidates.is_empty());
    assert!(!found.candidates[0].engine);
    assert!(found.candidates.last().unwrap().engine);
}

#[test]
fn a_symbol_only_the_engine_has_is_found_as_the_decisive_one() {
    let w = world();
    let found = w.project.definitions(&DefinitionQuery {
        file: "Source/Game/Private/Mine.cpp",
        name: "AActor",
        qualifier: "",
    });
    assert!(found.decisive);
    assert!(found.candidates[0].engine);
}

#[test]
fn an_include_the_project_lacks_resolves_to_the_engine() {
    let w = world();
    let (path, engine) = w
        .project
        .resolve_include_or_engine("Source/Game/Public/Mine.h", "GameFramework/Actor.h")
        .expect("resolved");
    assert!(engine);
    assert_eq!(
        path,
        "Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h"
    );
    let (own, engine) = w
        .project
        .resolve_include_or_engine("Source/Game/Private/Mine.cpp", "Mine.h")
        .expect("resolved");
    assert!(!engine);
    assert_eq!(own, "Source/Game/Public/Mine.h");
    assert!(
        w.project
            .resolve_include_or_engine("Source/Game/Public/Mine.h", "Nothing.h")
            .is_none()
    );
}

#[test]
fn a_directly_included_engine_header_outranks_one_that_is_not() {
    let w = world();
    let included = w.project.included_files("Source/Game/Public/Mine.h");
    assert_eq!(
        included.get("Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h"),
        Some(&2)
    );
}

#[test]
fn ctrl_t_sees_the_engine_after_the_project() {
    let w = world();
    let mut picker = w.project.symbol_picker();
    let found = w.project.search_symbols(&mut picker, "Destroy", 10);
    // The project's `AMine::Destroy` and the engine's `AActor::Destroy`.
    assert!(found.iter().any(|m| !m.hit.engine), "{found:?}");
    assert!(found.iter().any(|m| m.hit.engine), "{found:?}");

    let actor = w.project.search_symbols(&mut picker, "AActor", 5);
    assert!(actor[0].hit.engine);
    assert_eq!(actor[0].hit.symbol.name, "AActor");
}

#[test]
fn without_the_engine_nothing_of_it_shows() {
    let w = world();
    w.project.set_engine(None);
    assert!(w.project.symbols_named("AActor").is_empty());
    let mut picker = w.project.symbol_picker();
    assert!(
        w.project
            .search_symbols(&mut picker, "AActor", 5)
            .iter()
            .all(|m| !m.hit.engine)
    );
}

#[test]
fn a_name_both_have_is_listed_once_as_the_projects() {
    let w = world();
    let mut picker = w.project.symbol_picker();
    let found = w.project.search_symbols(&mut picker, "FGuid", 10);
    let guids: Vec<_> = found
        .iter()
        .filter(|m| m.hit.symbol.name == "FGuid")
        .collect();
    assert_eq!(guids.len(), 1, "{found:?}");
    assert!(!guids[0].hit.engine);
}

#[test]
fn the_project_status_carries_the_engines_and_the_pause_reaches_it() {
    let w = world();
    let status = w.project.status();
    let engine = status.engine.expect("engine status");
    assert_eq!(engine.files, 5);
    assert!(engine.engine.is_none());

    w.project.set_paused(true);
    assert!(
        w.project
            .engine()
            .unwrap()
            .inner
            .paused
            .load(std::sync::atomic::Ordering::SeqCst)
    );
    w.project.set_paused(false);
    assert!(
        !w.project
            .engine()
            .unwrap()
            .inner
            .paused
            .load(std::sync::atomic::Ordering::SeqCst)
    );

    w.project.set_engine(None);
    assert!(w.project.status().engine.is_none());
}
