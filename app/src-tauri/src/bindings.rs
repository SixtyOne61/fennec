//! TypeScript bindings of the IPC types, generated with `ts-rs` into
//! `app/src/lib/bindings/` (committed). `ipc.ts` imports them.
//!
//! The test below generates them into a temporary folder and fails when the
//! committed files differ, so a Rust change that the frontend has not seen
//! fails CI. To update them after changing an IPC type:
//!
//! ```text
//! FENNEC_UPDATE_BINDINGS=1 cargo test -p fennec-app bindings
//! ```
//!
//! Only tests derive `TS`: the crates' `ts` features and `ts-rs` are
//! dev-dependencies of this crate, never in a release build.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use ts_rs::{Config, TS};

/// The committed bindings.
fn committed_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/bindings")
}

/// Every type the frontend sends or receives; their dependencies follow.
fn export_all(dir: &Path) {
    // `u64` ids and byte counts stay below 2^53: JavaScript numbers.
    let cfg = Config::new().with_large_int("number").with_out_dir(dir);
    macro_rules! export {
        ($($t:ty),* $(,)?) => {
            $(<$t as TS>::export_all(&cfg).expect(stringify!($t));)*
        };
    }
    export!(
        // Events and bootstrap.
        crate::events::UiEvent,
        crate::commands::Bootstrap,
        crate::commands::ModuleView,
        crate::core::AiRuntimeEvent,
        // Project, build and run.
        crate::session::OpenedProject,
        crate::session::Outcome,
        fennec_core::Resolution,
        fennec_core::Action,
        fennec_settings::Layout,
        fennec_settings::Settings,
        fennec_settings::RecentProject,
        fennec_unreal::clean::CleanTarget,
        fennec_unreal::source_access::Status,
        crate::cli::Goto,
        // Files, search and the index.
        crate::commands::FileContent,
        crate::commands::TreeEntry,
        crate::commands::FuzzyResult,
        crate::search::QueryArgs,
        crate::commands::IndexDefinitions,
        crate::commands::LocalDeclaration,
        crate::commands::IncludeView,
        crate::commands::IndexSymbolMatch,
        crate::commands::OutlineView,
        // AI and the hand-off.
        fennec_ai::InstallStatus,
        fennec_ai::SemanticHit,
        crate::commands::ExplainTarget,
        crate::commands::ExplainEvent,
        crate::handoff::ErrorLocation,
        crate::handoff::Handoff,
        crate::mcp::McpInfo,
        // Debugger.
        crate::session::DebugTarget,
        crate::session::DebugStatus,
        crate::session::DebugStepKind,
        crate::session::DebugStack,
        crate::session::DebugVariables,
        crate::session::DebugProcess,
    );
}

/// The `.ts` files under `dir`, by name, with Unix line ends (a Windows
/// checkout may have turned them into CRLF).
fn read_dir(dir: &Path) -> BTreeMap<String, String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return BTreeMap::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "ts"))
        .map(|e| {
            let text = std::fs::read_to_string(e.path()).expect("binding");
            (
                e.file_name().to_string_lossy().into_owned(),
                text.replace("\r\n", "\n"),
            )
        })
        .collect()
}

#[test]
fn bindings_are_up_to_date() {
    let tmp = tempfile::tempdir().expect("temp dir");
    export_all(tmp.path());
    let generated = read_dir(tmp.path());
    assert!(generated.contains_key("UiEvent.ts"), "nothing generated");
    let committed_dir = committed_dir();
    if std::env::var_os("FENNEC_UPDATE_BINDINGS").is_some() {
        std::fs::create_dir_all(&committed_dir).expect("bindings dir");
        for name in read_dir(&committed_dir).keys() {
            if !generated.contains_key(name) {
                std::fs::remove_file(committed_dir.join(name)).expect("stale binding");
            }
        }
        for (name, text) in &generated {
            std::fs::write(committed_dir.join(name), text).expect("binding");
        }
        return;
    }
    let committed = read_dir(&committed_dir);
    let mut stale: Vec<String> = generated
        .iter()
        .filter(|(name, text)| committed.get(*name) != Some(*text))
        .map(|(name, _)| format!("{name} (changed or missing)"))
        .collect();
    stale.extend(
        committed
            .keys()
            .filter(|name| !generated.contains_key(*name))
            .map(|name| format!("{name} (no longer generated)")),
    );
    assert!(
        stale.is_empty(),
        "app/src/lib/bindings is out of date; run `FENNEC_UPDATE_BINDINGS=1 cargo test -p fennec-app bindings` and commit:\n{}",
        stale.join("\n")
    );
}
