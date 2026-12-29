//! Errors of the IPC commands the user reaches in normal use (build, play,
//! debug, attach, steps, open file, clean, regenerate, Live Coding), as
//! stable keys the frontend translates (`error.*` in its locales, like the
//! `notice.*` keys). A detail that is not translated (a path, an OS
//! message) follows the key after `": "` (`with`). Other errors stay plain
//! English text: the frontend shows them as they are.

pub const NO_PROJECT: &str = "error.noProject";
pub const NO_SELECTION: &str = "error.noSelection";
pub const NOT_UNREAL: &str = "error.notUnreal";
pub const BUILD_RUNNING: &str = "error.buildRunning";
pub const ALREADY_RUNNING: &str = "error.alreadyRunning";
pub const NOTHING_TO_RUN: &str = "error.nothingToRun";
pub const CANNOT_START: &str = "error.cannotStart";
pub const DEBUG_MODULE_OFF: &str = "error.debugModuleOff";
pub const DEBUG_UNREAL_ONLY: &str = "error.debugUnrealOnly";
pub const DEBUG_ACTIVE: &str = "error.debugActive";
pub const DEBUG_NOT_PAUSED: &str = "error.debugNotPaused";
pub const DEBUGGEE_WENT_ON: &str = "error.debuggeeWentOn";
pub const NO_LOCALS: &str = "error.noLocals";
pub const BREAKPOINTS_UNREAL_ONLY: &str = "error.breakpointsUnrealOnly";
pub const BREAKPOINT_FILE: &str = "error.breakpointFile";
pub const DISCOVERY_UNAVAILABLE: &str = "error.discoveryUnavailable";
pub const CLEAN_BUSY: &str = "error.cleanBusy";
/// The Unreal plugin is replaced and the editor settings written only while
/// no editor runs.
pub const CLOSE_EDITORS: &str = "error.closeEditors";
pub const PLUGIN_INSTALL: &str = "error.pluginInstall";
pub const BINARY_FILE: &str = "error.binaryFile";
/// The file chosen in "Import settings" cannot be used.
pub const SETTINGS_FILE: &str = "error.settingsFile";

/// `key` with an untranslated `detail`: `error.cannotStart: UnrealBuildTool.exe: …`.
pub fn with(key: &str, detail: impl std::fmt::Display) -> String {
    format!("{key}: {detail}")
}

#[cfg(test)]
const ALL: &[&str] = &[
    NO_PROJECT,
    NO_SELECTION,
    NOT_UNREAL,
    BUILD_RUNNING,
    ALREADY_RUNNING,
    NOTHING_TO_RUN,
    CANNOT_START,
    DEBUG_MODULE_OFF,
    DEBUG_UNREAL_ONLY,
    DEBUG_ACTIVE,
    DEBUG_NOT_PAUSED,
    DEBUGGEE_WENT_ON,
    NO_LOCALS,
    BREAKPOINTS_UNREAL_ONLY,
    BREAKPOINT_FILE,
    DISCOVERY_UNAVAILABLE,
    CLEAN_BUSY,
    CLOSE_EDITORS,
    PLUGIN_INSTALL,
    BINARY_FILE,
    SETTINGS_FILE,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_stable_error_keys() {
        for key in ALL {
            let name = key.strip_prefix("error.").expect(key);
            assert!(
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric()),
                "{key}"
            );
        }
    }

    #[test]
    fn every_key_is_translated() {
        let en = include_str!("../../src/locales/en.ts");
        let fr = include_str!("../../src/locales/fr.ts");
        for key in ALL {
            let entry = format!("\"{key}\":");
            assert!(en.contains(&entry), "{key} missing in en.ts");
            assert!(fr.contains(&entry), "{key} missing in fr.ts");
        }
    }

    #[test]
    fn a_detail_follows_the_key() {
        assert_eq!(
            with(CANNOT_START, "ubt.exe: not found"),
            "error.cannotStart: ubt.exe: not found"
        );
    }
}
