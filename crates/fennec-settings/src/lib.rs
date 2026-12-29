//! Settings (`settings.toml` in the OS config dir), recent projects and
//! per-project state (in the OS data dir). Nothing is written inside projects.

mod external_agent;
mod external_editor;
pub mod share;

pub use external_agent::{
    AgentPreset, AgentValues, CLAUDE_TEMPLATE, CODEX_TEMPLATE, TemplateError, agent_command,
    agent_template, split_template,
};
pub use external_editor::{EditorPreset, external_editor_command};

use fennec_core::{RunMode, Selection};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("no Fennec settings in this file")]
    NotSettings,
    #[error("invalid settings file: {0}")]
    Toml(#[from] toml::de::Error),
    #[error(transparent)]
    TomlSer(#[from] toml::ser::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct General {
    /// `auto` (OS language), `en` or `fr`.
    pub language: String,
    /// `auto` (OS theme), `light` or `dark`.
    pub theme: String,
    /// Accent color: `blue`, `klein`, `teal` or `indigo`.
    pub accent: String,
    pub external_editor: ExternalEditor,
    /// Explorer "Open with Fennec" entry (Windows).
    pub context_menu: bool,
    /// Serve the read-only MCP pipe to `fennec mcp` (ADR-0010). Off by
    /// default: nothing is listening until the user turns it on.
    pub mcp: bool,
    /// "Ask the external agent": the agent launched with a context file.
    /// Off (`none`) by default.
    pub external_agent: ExternalAgent,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            theme: "auto".into(),
            accent: "blue".into(),
            external_editor: ExternalEditor::default(),
            context_menu: true,
            mcp: false,
            external_agent: ExternalAgent::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ExternalAgent {
    pub preset: AgentPreset,
    /// For `custom`: a command template with `{contextFile}`, `{root}`,
    /// `{file}` and `{line}`.
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ExternalEditor {
    pub preset: EditorPreset,
    /// For `custom`: a command line with `{file}`, `{line}` and `{column}`.
    pub command: String,
}

impl Default for ExternalEditor {
    fn default() -> Self {
        Self {
            preset: EditorPreset::VsCode,
            command: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Notifications {
    /// Toast on the first error of a session.
    pub toast: bool,
    /// OS notification + taskbar badge when the window is unfocused.
    pub os: bool,
    /// Lowest severity that triggers an OS notification: `error` or `warning`.
    pub os_min_severity: String,
    /// Bring the window to the front when a debug session stops (module
    /// `debug`): a breakpoint, a step, an ensure, a crash.
    pub focus_on_debug_stop: bool,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            toast: true,
            os: true,
            os_min_severity: "error".into(),
            focus_on_debug_stop: true,
        }
    }
}

/// `[files]`: exclusions for the tree, fuzzy file search and text search.
/// Globs use `.gitignore` syntax relative to the project root.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Files {
    /// Extra excludes on top of ignore files and the default folders:
    /// dimmed in the tree, left out of every search.
    pub exclude: Vec<String>,
    /// Left out of fuzzy file search (Ctrl+P) only.
    pub fuzzy_exclude: Vec<String>,
}

impl Default for Files {
    fn default() -> Self {
        Self {
            exclude: Vec::new(),
            // Same as `fennec_files::DEFAULT_FUZZY_EXCLUDES`.
            fuzzy_exclude: vec!["*.uasset".into(), "*.umap".into()],
        }
    }
}

/// Everything in `settings.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Settings {
    pub general: General,
    pub notifications: Notifications,
    pub files: Files,
    /// Action id -> key combo, e.g. `build = "Ctrl+Shift+B"`.
    pub keybindings: BTreeMap<String, String>,
    /// `[modules.<id>]`: `enabled` plus the module's own settings.
    #[cfg_attr(feature = "ts", ts(type = "Record<string, Record<string, unknown>>"))]
    pub modules: BTreeMap<String, Map<String, Value>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            general: General::default(),
            notifications: Notifications::default(),
            files: Files::default(),
            keybindings: default_keybindings(),
            modules: BTreeMap::new(),
        }
    }
}

/// Visual Studio scheme (spec, "Default keybindings").
pub fn default_keybindings() -> BTreeMap<String, String> {
    [
        ("play", "F5"),
        ("run_without_build", "Ctrl+F5"),
        ("stop", "Shift+F5"),
        ("build", "Ctrl+Shift+B"),
        ("command_palette", "Ctrl+Shift+P"),
        ("open_project", "Ctrl+O"),
        ("toggle_problems", "Ctrl+Shift+M"),
        ("next_problem", "F8"),
        ("previous_problem", "Shift+F8"),
        ("settings", "Ctrl+,"),
        ("close_tab", "Ctrl+W"),
        ("previous_tab", "Ctrl+Tab"),
        ("navigate_back", "Alt+Left"),
        ("navigate_forward", "Alt+Right"),
        ("toggle_sidebar", "Ctrl+B"),
        ("quick_open", "Ctrl+P"),
        ("find_in_files", "Ctrl+Shift+F"),
        ("go_to_definition", "F12"),
        ("find_usages", "Shift+F12"),
        ("toggle_header_source", "Alt+O"),
        ("go_to_symbol", "Ctrl+T"),
        ("file_outline", "Ctrl+Shift+O"),
        // No default key: from the command palette.
        ("who_includes", ""),
        // No default key: bound in Settings by those who want one.
        ("reveal_active_file", ""),
        // AI explanations (spec 3b): the selection, else the symbol at
        // the cursor (phase 4 ticket 07); the others from the palette.
        ("explain_symbol", "Ctrl+Alt+E"),
        ("explain_file", ""),
        ("explain_error", ""),
        // A question answered from semantic search (phase 4 ticket 10):
        // the Search view's Ask, Ctrl+Enter there.
        ("ask_project", ""),
        // Module `debug`: F9 on the cursor line of the viewer; "Remove all
        // breakpoints" from the palette.
        ("toggle_breakpoint", "F9"),
        // Debug: build like Play, then the editor under the debugger.
        ("debug", "Alt+F5"),
        ("remove_all_breakpoints", ""),
        // "Attach to process…" (also in the Debug button's menu).
        ("debug_attach", ""),
        // During a debug session. F5 is Continue only while paused (else
        // Play): the keyboard picks the action that applies.
        ("debug_continue", "F5"),
        ("debug_pause", "Ctrl+Alt+Pause"),
        ("debug_step_over", "F10"),
        ("debug_step_into", "F11"),
        ("debug_step_out", "Shift+F11"),
        // Shows or hides the Debug side panel during a session.
        ("debug_panel", ""),
        // Collapses the bottom panel to its tab bar, or opens it again.
        ("toggle_bottom_panel", "Ctrl+J"),
        // Shows or hides the AI side panel (module `ai`, its explanations).
        ("toggle_ai_panel", ""),
    ]
    .into_iter()
    .map(|(a, k)| (a.to_string(), k.to_string()))
    .collect()
}

impl Settings {
    /// Module enabled flags as saved (`[modules.x] enabled = ...`).
    pub fn module_enabled(&self) -> BTreeMap<String, bool> {
        self.modules
            .iter()
            .filter_map(|(id, m)| {
                m.get("enabled")
                    .and_then(Value::as_bool)
                    .map(|b| (id.clone(), b))
            })
            .collect()
    }

    /// Module settings without the `enabled` flag.
    pub fn module_values(&self) -> BTreeMap<String, Map<String, Value>> {
        self.modules
            .iter()
            .map(|(id, m)| {
                let mut m = m.clone();
                m.remove("enabled");
                (id.clone(), m)
            })
            .collect()
    }

    /// Keybindings with defaults filled in for actions the file does not set.
    pub fn effective_keybindings(&self) -> BTreeMap<String, String> {
        let mut k = default_keybindings();
        k.extend(self.keybindings.clone());
        k
    }
}

/// Where Fennec keeps its files.
#[derive(Debug, Clone)]
pub struct Store {
    config_dir: PathBuf,
    data_dir: PathBuf,
}

const MAX_RECENT: usize = 15;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RecentProject {
    pub path: PathBuf,
    pub name: String,
    pub provider: String,
    /// Milliseconds since the Unix epoch.
    pub last_opened: u64,
}

/// What Fennec remembers about one project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectState {
    pub selection: Option<Selection>,
    pub run_mode: Option<RunMode>,
    /// Editor log categories hidden by the user.
    pub muted_categories: Vec<String>,
    /// Project file chosen when a folder had several candidates.
    pub chosen_file: Option<PathBuf>,
    /// Startup project for a .NET solution.
    pub startup_project: Option<PathBuf>,
    /// Extra arguments for Play / Run, as typed (e.g. `-binnedmalloc3`).
    pub launch_args: String,
    pub layout: Layout,
    /// Files recently opened in the viewer, most recent first: relative to
    /// the project root, `/`-separated (Ctrl+P ranks them first).
    pub recent_files: Vec<String>,
    /// Breakpoints (module `debug`): lines by file, the file relative to the
    /// project root or, for an engine file, `Engine/...`; `/`-separated.
    pub breakpoints: BTreeMap<String, Vec<u32>>,
}

/// Workspace layout remembered per project. Values are checked by the UI;
/// anything missing or invalid falls back to its default there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Layout {
    /// Height of the file viewer, in % of the main area.
    pub viewer_split: Option<f32>,
    /// Bottom panel collapsed to its tab bar; `None` (old state files) means
    /// expanded.
    pub bottom_collapsed: Option<bool>,
    /// Active bottom tab (`editor`, `build`, `run`, `problems`).
    pub tab: Option<String>,
    /// Hidden console levels per pane (`v`, `l`, `d`, `w`, `e`).
    pub hidden_levels: BTreeMap<String, Vec<String>>,
    /// Problems grouped by file.
    pub group_problems_by_file: bool,
    /// Files open in the viewer, in tab order.
    pub viewer_tabs: Vec<ViewerTab>,
    /// Path of the active viewer tab.
    pub active_viewer_tab: Option<PathBuf>,
    /// Sidebar width in pixels.
    pub sidebar_width: Option<f32>,
    /// Sidebar shown; `None` (old state files) means shown.
    pub sidebar_visible: Option<bool>,
    /// Active sidebar view (`files`, `search`).
    pub sidebar_view: Option<String>,
    /// Expanded folders of the file tree, `/`-separated, relative to the
    /// project root.
    pub expanded_folders: Vec<String>,
    /// Search view mode (`text`, `semantic`); `None` means text.
    pub search_mode: Option<String>,
    /// AI side panel open; `None` (old state files) means closed.
    pub ai_panel_open: Option<bool>,
    /// AI side panel width in pixels.
    pub ai_panel_width: Option<f32>,
    /// Debug side panel (module `debug`) shown during a debug session;
    /// `None` means shown.
    pub debug_panel_open: Option<bool>,
    /// Debug side panel width in pixels.
    pub debug_panel_width: Option<f32>,
    /// The call stack shows the engine's frames; `None` means shown.
    pub debug_engine_frames: Option<bool>,
}

/// One file viewer tab remembered per project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ViewerTab {
    pub path: PathBuf,
    /// Line last navigated to (1-based).
    pub line: Option<u32>,
    pub pinned: bool,
}

impl Layout {
    /// Drops what no longer exists on disk (silently, on restore): viewer
    /// tabs whose file is gone and expanded folders that are gone.
    pub fn drop_missing(&mut self, project_root: &Path) {
        self.drop_missing_tabs();
        self.expanded_folders.retain(|rel| {
            let rel = Path::new(rel);
            rel.is_relative()
                && rel
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
                && project_root.join(rel).is_dir()
        });
    }

    /// Drops viewer tabs whose file no longer exists (silently, on restore).
    pub fn drop_missing_tabs(&mut self) {
        self.viewer_tabs.retain(|t| t.path.is_file());
        if let Some(active) = &self.active_viewer_tab
            && !self.viewer_tabs.iter().any(|t| same_path(&t.path, active))
        {
            self.active_viewer_tab = None;
        }
    }
}

impl Store {
    /// Standard OS locations (`%APPDATA%\Fennec`, `~/.config/fennec`...).
    pub fn system() -> Option<Self> {
        let dirs = directories::ProjectDirs::from("", "", "Fennec")?;
        Some(Self::at(dirs.config_dir(), dirs.data_dir()))
    }

    pub fn at(config_dir: &Path, data_dir: &Path) -> Self {
        Self {
            config_dir: config_dir.to_path_buf(),
            data_dir: data_dir.to_path_buf(),
        }
    }

    pub fn settings_path(&self) -> PathBuf {
        self.config_dir.join("settings.toml")
    }

    /// Loads settings; a missing file gives defaults. A broken file is kept
    /// aside as `settings.toml.bak` and defaults are used.
    pub fn load_settings(&self) -> Settings {
        let path = self.settings_path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Settings::default();
        };
        match toml::from_str(&text) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("invalid {}: {e}; using defaults", path.display());
                let _ = std::fs::copy(&path, path.with_extension("toml.bak"));
                Settings::default()
            }
        }
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), SettingsError> {
        write_atomic(
            &self.settings_path(),
            toml::to_string_pretty(settings)?.as_bytes(),
        )
    }

    /// Copies `settings.toml` to `settings.before-import.toml`, beside it;
    /// `None` when there is nothing to copy yet.
    pub fn backup_settings(&self) -> Result<Option<PathBuf>, SettingsError> {
        let path = self.settings_path();
        if !path.exists() {
            return Ok(None);
        }
        let backup = path.with_file_name("settings.before-import.toml");
        std::fs::copy(&path, &backup)?;
        Ok(Some(backup))
    }

    fn recent_path(&self) -> PathBuf {
        self.data_dir.join("recent.json")
    }

    pub fn recent_projects(&self) -> Vec<RecentProject> {
        std::fs::read(self.recent_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Moves `project` to the top of the list.
    pub fn touch_recent(
        &self,
        project: RecentProject,
    ) -> Result<Vec<RecentProject>, SettingsError> {
        let mut list = self.recent_projects();
        list.retain(|p| !same_path(&p.path, &project.path));
        list.insert(0, project);
        list.truncate(MAX_RECENT);
        write_atomic(&self.recent_path(), &serde_json::to_vec_pretty(&list)?)?;
        Ok(list)
    }

    pub fn forget_recent(&self, path: &Path) -> Result<Vec<RecentProject>, SettingsError> {
        let mut list = self.recent_projects();
        list.retain(|p| !same_path(&p.path, path));
        write_atomic(&self.recent_path(), &serde_json::to_vec_pretty(&list)?)?;
        Ok(list)
    }

    fn project_state_path(&self, project_root: &Path) -> PathBuf {
        self.data_dir
            .join("projects")
            .join(format!("{:016x}.json", path_hash(project_root)))
    }

    pub fn project_state(&self, project_root: &Path) -> ProjectState {
        std::fs::read(self.project_state_path(project_root))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_project_state(
        &self,
        project_root: &Path,
        state: &ProjectState,
    ) -> Result<(), SettingsError> {
        write_atomic(
            &self.project_state_path(project_root),
            &serde_json::to_vec_pretty(state)?,
        )
    }
}

/// Paths compare case-insensitively on Windows.
fn same_path(a: &Path, b: &Path) -> bool {
    normalized(a) == normalized(b)
}

fn normalized(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_end_matches('/');
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s.to_string()
    }
}

/// FNV-1a: stable across Rust versions, unlike `DefaultHasher`.
fn path_hash(p: &Path) -> u64 {
    normalized(p).bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), SettingsError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let t = tempfile::tempdir().unwrap();
        let s = Store::at(&t.path().join("cfg"), &t.path().join("data"));
        (t, s)
    }

    #[test]
    fn missing_file_gives_defaults_and_roundtrips() {
        let (_t, s) = store();
        let mut settings = s.load_settings();
        assert_eq!(settings, Settings::default());
        settings.general.language = "fr".into();
        let mut unreal = Map::new();
        unreal.insert("enabled".into(), Value::Bool(false));
        unreal.insert("build_while_editor_open".into(), Value::from("ask"));
        settings.modules.insert("unreal".into(), unreal);
        s.save_settings(&settings).unwrap();
        let back = s.load_settings();
        assert_eq!(back, settings);
        assert_eq!(back.module_enabled().get("unreal"), Some(&false));
        assert!(!back.module_values()["unreal"].contains_key("enabled"));
    }

    #[test]
    fn explain_has_its_own_default_key() {
        let k = default_keybindings();
        assert_eq!(k["explain_symbol"], "Ctrl+Alt+E");
        // No two default actions share a key, but Continue: F5 is Play
        // except while a debug session is paused.
        let mut keys: Vec<&String> = k
            .iter()
            .filter(|(action, key)| !key.is_empty() && *action != "debug_continue")
            .map(|(_, key)| key)
            .collect();
        let all = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), all, "two default actions share a key");
        assert_eq!(k["debug_continue"], k["play"]);
    }

    #[test]
    fn debug_session_keys_follow_visual_studio() {
        let k = default_keybindings();
        assert_eq!(k["debug_continue"], "F5");
        assert_eq!(k["debug_pause"], "Ctrl+Alt+Pause");
        assert_eq!(k["debug_step_over"], "F10");
        assert_eq!(k["debug_step_into"], "F11");
        assert_eq!(k["debug_step_out"], "Shift+F11");
        assert!(Notifications::default().focus_on_debug_stop);
    }

    #[test]
    fn partial_file_keeps_defaults_and_broken_file_is_backed_up() {
        let (_t, s) = store();
        std::fs::create_dir_all(s.settings_path().parent().unwrap()).unwrap();
        std::fs::write(s.settings_path(), "[keybindings]\nbuild = \"F7\"\n").unwrap();
        let k = s.load_settings().effective_keybindings();
        assert_eq!(k["build"], "F7");
        assert_eq!(k["play"], "F5");
        std::fs::write(s.settings_path(), "this is = = not toml").unwrap();
        assert_eq!(s.load_settings(), Settings::default());
        assert!(s.settings_path().with_extension("toml.bak").exists());
    }

    #[test]
    fn files_section_defaults_and_old_files_still_load() {
        let (_t, s) = store();
        std::fs::create_dir_all(s.settings_path().parent().unwrap()).unwrap();
        // A file written before `[files]` existed.
        std::fs::write(s.settings_path(), "[general]\nlanguage = \"fr\"\n").unwrap();
        let loaded = s.load_settings();
        assert_eq!(loaded.general.language, "fr");
        assert_eq!(loaded.files, Files::default());
        assert_eq!(loaded.files.fuzzy_exclude, vec!["*.uasset", "*.umap"]);
        assert!(loaded.files.exclude.is_empty());

        // Only `exclude` set: the fuzzy defaults stay; an explicit empty
        // list is kept as the user's choice.
        std::fs::write(s.settings_path(), "[files]\nexclude = [\"*.pdb\"]\n").unwrap();
        let f = s.load_settings().files;
        assert_eq!(f.exclude, vec!["*.pdb"]);
        assert_eq!(f.fuzzy_exclude, Files::default().fuzzy_exclude);
        std::fs::write(s.settings_path(), "[files]\nfuzzy_exclude = []\n").unwrap();
        assert!(s.load_settings().files.fuzzy_exclude.is_empty());

        let mut settings = Settings::default();
        settings.files.exclude.push("Content/Movies/".into());
        s.save_settings(&settings).unwrap();
        assert_eq!(s.load_settings(), settings);
    }

    #[test]
    fn mcp_is_off_by_default_and_in_old_files() {
        assert!(!Settings::default().general.mcp);
        let (_t, s) = store();
        std::fs::create_dir_all(s.settings_path().parent().unwrap()).unwrap();
        std::fs::write(s.settings_path(), "[general]\nlanguage = \"fr\"\n").unwrap();
        assert!(!s.load_settings().general.mcp);
        std::fs::write(s.settings_path(), "[general]\nmcp = true\n").unwrap();
        assert!(s.load_settings().general.mcp);
    }

    #[test]
    fn external_agent_is_off_by_default_and_round_trips() {
        assert_eq!(
            Settings::default().general.external_agent.preset,
            AgentPreset::None
        );
        let (_t, s) = store();
        std::fs::create_dir_all(s.settings_path().parent().unwrap()).unwrap();
        std::fs::write(s.settings_path(), "[general]\nlanguage = \"fr\"\n").unwrap();
        assert_eq!(
            s.load_settings().general.external_agent,
            ExternalAgent::default()
        );
        let mut settings = Settings::default();
        settings.general.external_agent = ExternalAgent {
            preset: AgentPreset::Custom,
            command: r#""C:\a b\agent.exe" --file "{contextFile}""#.into(),
        };
        s.save_settings(&settings).unwrap();
        assert_eq!(s.load_settings(), settings);
        let text = std::fs::read_to_string(s.settings_path()).unwrap();
        assert!(text.contains("preset = \"custom\""), "{text}");
    }

    #[test]
    fn recent_projects_dedupe_and_cap() {
        let (_t, s) = store();
        for i in 0..20 {
            s.touch_recent(RecentProject {
                path: format!("C:/p/{i}").into(),
                name: i.to_string(),
                provider: "dotnet".into(),
                last_opened: i,
            })
            .unwrap();
        }
        let list = s
            .touch_recent(RecentProject {
                path: "C:/p/5".into(),
                name: "5".into(),
                provider: "dotnet".into(),
                last_opened: 99,
            })
            .unwrap();
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0].last_opened, 99);
        assert_eq!(list.iter().filter(|p| p.name == "5").count(), 1);
        let list = s.forget_recent(Path::new("C:/p/5")).unwrap();
        assert!(list.iter().all(|p| p.name != "5"));
    }

    #[test]
    fn project_state_roundtrip() {
        let (_t, s) = store();
        let root = Path::new("C:/Projects/Bastion");
        assert_eq!(s.project_state(root), ProjectState::default());
        let st = ProjectState {
            muted_categories: vec!["LogStreaming".into()],
            launch_args: "-binnedmalloc3".into(),
            ..Default::default()
        };
        s.save_project_state(root, &st).unwrap();
        assert_eq!(s.project_state(root), st);
    }

    #[test]
    fn recent_files_roundtrip_and_old_state_files_still_load() {
        let (_t, s) = store();
        let root = Path::new("C:/Projects/Bastion");
        let st = ProjectState {
            recent_files: vec!["Source/A.h".into(), "Config/DefaultGame.ini".into()],
            ..Default::default()
        };
        s.save_project_state(root, &st).unwrap();
        assert_eq!(s.project_state(root), st);

        // A state file written before recent files existed.
        let old: ProjectState =
            serde_json::from_str(r#"{"launch_args":"-log","layout":{"tab":"build"}}"#).unwrap();
        assert!(old.recent_files.is_empty());
        assert_eq!(old.launch_args, "-log");
    }

    #[test]
    fn layout_roundtrip_and_old_state_files_still_load() {
        let (_t, s) = store();
        let root = Path::new("C:/Projects/Bastion");
        let st = ProjectState {
            layout: Layout {
                viewer_split: Some(40.0),
                bottom_collapsed: Some(true),
                tab: Some("problems".into()),
                hidden_levels: BTreeMap::from([("editor".into(), vec!["v".into(), "l".into()])]),
                group_problems_by_file: true,
                ..Default::default()
            },
            ..Default::default()
        };
        s.save_project_state(root, &st).unwrap();
        assert_eq!(s.project_state(root), st);

        // A state file written before the layout existed.
        let old: ProjectState =
            serde_json::from_str(r#"{"muted_categories":["LogStreaming"]}"#).unwrap();
        assert_eq!(old.layout, Layout::default());
        assert_eq!(old.layout.bottom_collapsed, None);
        assert_eq!(old.muted_categories, vec!["LogStreaming"]);
    }

    #[test]
    fn viewer_tabs_roundtrip_and_old_layouts_still_load() {
        let (t, s) = store();
        let root = Path::new("C:/Projects/Bastion");
        let st = ProjectState {
            layout: Layout {
                viewer_split: Some(55.0),
                viewer_tabs: vec![
                    ViewerTab {
                        path: "C:/Projects/Bastion/Source/A.h".into(),
                        line: None,
                        pinned: true,
                    },
                    ViewerTab {
                        path: "C:/Projects/Bastion/Source/A.cpp".into(),
                        line: Some(42),
                        pinned: false,
                    },
                ],
                active_viewer_tab: Some("C:/Projects/Bastion/Source/A.cpp".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        s.save_project_state(root, &st).unwrap();
        assert_eq!(s.project_state(root), st);

        // A layout written before viewer tabs existed.
        let old: ProjectState = serde_json::from_str(
            r#"{"launch_args":"-log","layout":{"viewerSplit":40.0,"tab":"build","hiddenLevels":{},"groupProblemsByFile":false}}"#,
        )
        .unwrap();
        assert_eq!(old.layout.viewer_split, Some(40.0));
        assert!(old.layout.viewer_tabs.is_empty());
        assert_eq!(old.layout.active_viewer_tab, None);

        // Tabs whose file is gone are dropped, with the active tab if it was one.
        let kept = t.path().join("Kept.cpp");
        std::fs::write(&kept, "int x;").unwrap();
        let gone = t.path().join("Gone.cpp");
        let mut layout = Layout {
            viewer_tabs: vec![
                ViewerTab {
                    path: kept.clone(),
                    ..Default::default()
                },
                ViewerTab {
                    path: gone.clone(),
                    ..Default::default()
                },
            ],
            active_viewer_tab: Some(gone),
            ..Default::default()
        };
        layout.drop_missing_tabs();
        assert_eq!(layout.viewer_tabs.len(), 1);
        assert_eq!(layout.viewer_tabs[0].path, kept);
        assert_eq!(layout.active_viewer_tab, None);
    }

    #[test]
    fn sidebar_roundtrip_and_old_layouts_still_load() {
        let (t, s) = store();
        let root = t.path().join("Game");
        std::fs::create_dir_all(root.join("Source/Game")).unwrap();
        let st = ProjectState {
            layout: Layout {
                sidebar_width: Some(312.0),
                sidebar_visible: Some(false),
                sidebar_view: Some("search".into()),
                expanded_folders: vec!["Source".into(), "Source/Game".into()],
                ai_panel_open: Some(true),
                ai_panel_width: Some(420.0),
                debug_panel_open: Some(false),
                debug_panel_width: Some(350.0),
                debug_engine_frames: Some(false),
                ..Default::default()
            },
            ..Default::default()
        };
        s.save_project_state(&root, &st).unwrap();
        assert_eq!(s.project_state(&root), st);

        // A layout written before the sidebar existed.
        let old: ProjectState = serde_json::from_str(
            r#"{"layout":{"viewerSplit":40.0,"tab":"build","hiddenLevels":{},"groupProblemsByFile":false,"viewerTabs":[]}}"#,
        )
        .unwrap();
        assert_eq!(old.layout.sidebar_width, None);
        assert_eq!(old.layout.sidebar_visible, None);
        assert_eq!(old.layout.sidebar_view, None);
        assert_eq!(
            (old.layout.ai_panel_open, old.layout.ai_panel_width),
            (None, None)
        );
        assert_eq!(
            (
                old.layout.debug_panel_open,
                old.layout.debug_panel_width,
                old.layout.debug_engine_frames
            ),
            (None, None, None)
        );
        assert!(old.layout.expanded_folders.is_empty());

        // Folders that are gone, or that point outside the project, are dropped.
        let mut layout = Layout {
            expanded_folders: vec![
                "Source".into(),
                "Gone".into(),
                "Source/Game".into(),
                "../Game".into(),
                root.to_string_lossy().into_owned(),
            ],
            ..Default::default()
        };
        layout.drop_missing(&root);
        assert_eq!(layout.expanded_folders, vec!["Source", "Source/Game"]);
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_compare_case_insensitively() {
        assert!(same_path(
            Path::new(r"C:\Projects\Game\"),
            Path::new("c:/projects/game")
        ));
    }

    #[test]
    fn breakpoints_survive_a_restart() {
        let (_t, s) = store();
        let root = Path::new("C:/Projects/Game");
        assert!(s.project_state(root).breakpoints.is_empty());
        let mut st = ProjectState::default();
        st.breakpoints
            .insert("Source/Game/Hero.cpp".into(), vec![12, 40]);
        st.breakpoints
            .insert("Engine/Source/Runtime/Core/Private/A.cpp".into(), vec![3]);
        s.save_project_state(root, &st).unwrap();
        assert_eq!(s.project_state(root).breakpoints, st.breakpoints);
        // A state file from before breakpoints still reads.
        let old = serde_json::json!({"launch_args": "-log"});
        std::fs::write(s.project_state_path(root), old.to_string()).unwrap();
        let back = s.project_state(root);
        assert_eq!(back.launch_args, "-log");
        assert!(back.breakpoints.is_empty());
    }
}
