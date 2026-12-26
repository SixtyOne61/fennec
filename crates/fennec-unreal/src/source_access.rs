//! Fennec as the editor's "Source Code Editor": a small engine plugin
//! (`integrations/unreal/`) built for the project's engine, installed in it
//! and chosen in the editor settings (ADR-0013).
//!
//! It goes in `Engine/Plugins/Marketplace`, the one plugin folder whose build
//! rules an installed engine compiles: anywhere else under `Engine/Plugins`,
//! UnrealBuildTool finds no rules for it and every C++ project stops building.

use crate::engine::EngineInstall;
use fennec_core::CommandSpec;
use serde::Serialize;
use std::io;
use std::path::{Path, PathBuf};

const PLUGIN: &str = "FennecSourceCodeAccess";
/// The plugin's name of itself in `PreferredAccessor` (`GetFName`).
const ACCESSOR: &str = "Fennec";
const SECTION: &str = "[/Script/SourceCodeAccess.SourceCodeAccessSettings]";
const KEY: &str = "PreferredAccessor";
/// Kept in the installed plugin: the choice to put back when it is removed.
const PREVIOUS: &str = "previous-accessor.txt";

macro_rules! plugin_files {
    ($($rel:literal),* $(,)?) => {
        &[$(($rel, include_str!(concat!(
            "../../../integrations/unreal/FennecSourceCodeAccess/", $rel
        )))),*]
    };
}

/// The plugin's sources, by path in its folder.
const FILES: &[(&str, &str)] = plugin_files![
    "FennecSourceCodeAccess.uplugin",
    "Source/FennecSourceCodeAccess/FennecSourceCodeAccess.Build.cs",
    "Source/FennecSourceCodeAccess/Private/FennecSourceCodeAccessModule.cpp",
    "Source/FennecSourceCodeAccess/Private/FennecSourceCodeAccessor.cpp",
    "Source/FennecSourceCodeAccess/Private/FennecSourceCodeAccessor.h",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "SourceAccessStatus"))]
pub struct Status {
    /// The engine, as shown to the user.
    pub engine: String,
    pub installed: bool,
    /// Built from this version of the plugin, for this build of the engine.
    pub up_to_date: bool,
    /// The editor opens code in Fennec.
    pub preferred: bool,
}

/// Where things are for one engine.
struct Places {
    /// The plugin in the engine.
    plugin: PathBuf,
    /// Throwaway project the plugin is built in.
    host: PathBuf,
    editor_settings: PathBuf,
    engine_modules: PathBuf,
}

impl Places {
    fn of(engine: &EngineInstall, local: &Path) -> io::Result<Self> {
        let e = engine.root.join("Engine");
        let version = engine.version.as_deref().unwrap_or_default();
        let mut parts = version.split('.');
        let (major, minor) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        if major.parse::<u32>().is_ok_and(|m| m < 5) || minor.is_empty() {
            return Err(io::Error::other(format!("Unreal Engine {version}")));
        }
        // `FPaths::EngineUserDir`: an installed engine keeps its settings
        // with the user, by version.
        let user = if engine.installed_build {
            local.join("UnrealEngine").join(format!("{major}.{minor}"))
        } else {
            e.clone()
        };
        Ok(Self {
            plugin: e.join("Plugins/Marketplace").join(PLUGIN),
            host: local.join("Fennec/unreal/plugin-build"),
            editor_settings: user.join("Saved/Config/WindowsEditor/EditorSettings.ini"),
            engine_modules: e.join("Binaries/Win64/UnrealEditor.modules"),
        })
    }

    fn built(&self) -> PathBuf {
        self.host.join("Plugins").join(PLUGIN)
    }
}

fn local_app_data() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("no LOCALAPPDATA"))
}

pub fn status(engine: &EngineInstall) -> Status {
    let places = local_app_data().and_then(|l| Places::of(engine, &l));
    status_in(engine, places.ok().as_ref())
}

fn status_in(engine: &EngineInstall, places: Option<&Places>) -> Status {
    let modules = |p: &Places| p.plugin.join("Binaries/Win64/UnrealEditor.modules");
    let installed = places.is_some_and(|p| modules(p).is_file());
    Status {
        engine: engine.description(),
        installed,
        up_to_date: installed
            && places.is_some_and(|p| {
                same_sources(&p.plugin)
                    && build_id(&modules(p))
                        .is_some_and(|id| Some(id) == build_id(&p.engine_modules))
            }),
        preferred: places.is_some_and(|p| {
            read_ini(&p.editor_settings)
                .ok()
                .and_then(|i| get_value(&i.text))
                .is_some_and(|v| v == ACCESSOR)
        }),
    }
}

/// The editor refuses a plugin built for another build of the engine.
fn build_id(modules: &Path) -> Option<String> {
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(modules).ok()?).ok()?;
    Some(v["BuildId"].as_str()?.to_string())
}

fn same_sources(dir: &Path) -> bool {
    FILES.iter().all(|(rel, text)| {
        std::fs::read_to_string(dir.join(rel))
            .is_ok_and(|s| s.replace("\r\n", "\n") == text.replace("\r\n", "\n"))
    })
}

/// Writes the plugin in its throwaway project and returns the command that
/// builds it with the engine.
pub fn prepare(engine: &EngineInstall) -> io::Result<CommandSpec> {
    let places = Places::of(engine, &local_app_data()?)?;
    write_host(&places)?;
    let project = places.host.join("FennecPluginHost.uproject");
    let plugin = places.built().join(format!("{PLUGIN}.uplugin"));
    Ok(CommandSpec::new(
        engine.root.join("Engine/Build/BatchFiles/Build.bat"),
        &places.host,
    )
    .args(vec![
        "UnrealEditor".into(),
        "Win64".into(),
        "Development".into(),
        format!("-Project={}", project.display()),
        format!("-Plugin={}", plugin.display()),
        "-NoHotReload".into(),
        "-WaitMutex".into(),
        "-FromMsBuild".into(),
    ])
    .env("VSLANG", "1033")
    .env("DOTNET_CLI_UI_LANGUAGE", "en"))
}

fn write_host(places: &Places) -> io::Result<()> {
    remove_dir(&places.host)?;
    for (rel, text) in FILES {
        let file = places.built().join(rel);
        std::fs::create_dir_all(file.parent().expect("in the plugin"))?;
        std::fs::write(file, text)?;
    }
    std::fs::write(
        places.host.join("FennecPluginHost.uproject"),
        format!(r#"{{"FileVersion":3,"Plugins":[{{"Name":"{PLUGIN}","Enabled":true}}]}}"#),
    )
}

/// Puts the built plugin in the engine and chooses Fennec. No editor may run:
/// it holds the plugin's DLL and writes its settings when it closes.
pub fn install(engine: &EngineInstall) -> io::Result<()> {
    install_in(&Places::of(engine, &local_app_data()?)?)
}

fn install_in(places: &Places) -> io::Result<()> {
    let built = places.built();
    let ini = read_ini(&places.editor_settings)?;
    let current = get_value(&ini.text);
    // A new install over an old one keeps the choice made before the first.
    let previous = match &current {
        Some(c) if c == ACCESSOR => {
            std::fs::read_to_string(places.plugin.join(PREVIOUS)).unwrap_or_default()
        }
        c => c.clone().unwrap_or_default(),
    };

    // Complete beside its place first: a failed copy leaves nothing half done.
    let staged = places.plugin.with_extension("new");
    remove_dir(&staged)?;
    let copied = (|| {
        for (rel, _) in FILES {
            copy(&built.join(rel), &staged.join(rel))?;
        }
        for name in [
            format!("UnrealEditor-{PLUGIN}.dll"),
            format!("UnrealEditor-{PLUGIN}.pdb"),
            "UnrealEditor.modules".into(),
        ] {
            let rel = Path::new("Binaries/Win64").join(name);
            copy(&built.join(&rel), &staged.join(&rel))?;
        }
        std::fs::write(staged.join(PREVIOUS), previous)?;
        remove_dir(&places.plugin)?;
        std::fs::rename(&staged, &places.plugin)
    })();
    if copied.is_err() {
        let _ = remove_dir(&staged);
    }
    copied?;
    write_ini(
        &places.editor_settings,
        &ini,
        &set_value(&ini.text, Some(ACCESSOR)),
    )?;
    // Only the build's leftovers: the plugin is in place.
    let _ = remove_dir(&places.host);
    Ok(())
}

/// Takes the plugin out of the engine and puts the previous choice back
/// (unless the user chose another editor since).
pub fn remove(engine: &EngineInstall) -> io::Result<()> {
    remove_in(&Places::of(engine, &local_app_data()?)?)
}

fn remove_in(places: &Places) -> io::Result<()> {
    let ini = read_ini(&places.editor_settings)?;
    if get_value(&ini.text).is_some_and(|v| v == ACCESSOR) {
        let previous = std::fs::read_to_string(places.plugin.join(PREVIOUS)).unwrap_or_default();
        let previous = Some(previous.trim()).filter(|p| !p.is_empty());
        write_ini(
            &places.editor_settings,
            &ini,
            &set_value(&ini.text, previous),
        )?;
    }
    remove_dir(&places.plugin)
}

fn remove_dir(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to.parent().expect("in a folder"))?;
    std::fs::copy(from, to).map(|_| ())
}

// ------------------------------------------------------------ the .ini file

/// An `.ini` as text, and how it was written (Unreal uses UTF-16 as soon as
/// a value is not ASCII).
struct Ini {
    text: String,
    utf16: bool,
}

/// A missing file is an empty one (the editor never ran).
fn read_ini(path: &Path) -> io::Result<Ini> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let bad = || io::Error::other(format!("{}: unknown encoding", path.display()));
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let (units, _) = rest.as_chunks::<2>();
        let units: Vec<u16> = units.iter().map(|b| u16::from_le_bytes(*b)).collect();
        return Ok(Ini {
            text: String::from_utf16(&units).map_err(|_| bad())?,
            utf16: true,
        });
    }
    Ok(Ini {
        text: String::from_utf8(bytes).map_err(|_| bad())?,
        utf16: false,
    })
}

fn write_ini(path: &Path, was: &Ini, text: &str) -> io::Result<()> {
    if text == was.text {
        return Ok(());
    }
    let bytes = if was.utf16 {
        let mut b = vec![0xff, 0xfe];
        b.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        b
    } else {
        text.as_bytes().to_vec()
    };
    std::fs::create_dir_all(path.parent().expect("in a folder"))?;
    // Written beside, then swapped: these are all the user's editor settings.
    let tmp = path.with_extension("ini.fennec");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

fn value_of(line: &str) -> Option<&str> {
    let v = line.trim().strip_prefix(KEY)?.trim_start();
    v.strip_prefix('=').map(str::trim)
}

fn get_value(ini: &str) -> Option<String> {
    let mut inside = false;
    for line in ini.lines() {
        if line.trim_start().starts_with('[') {
            inside = line.trim() == SECTION;
        } else if inside && let Some(v) = value_of(line) {
            return Some(v.to_string());
        }
    }
    None
}

/// `ini` with the choice set, or taken out (`None`: Unreal's default).
/// Every other line stays as it is.
fn set_value(ini: &str, value: Option<&str>) -> String {
    let nl = if ini.contains('\n') && !ini.contains("\r\n") {
        "\n"
    } else {
        "\r\n"
    };
    let wanted = value.map(|v| format!("{KEY}={v}{nl}"));
    let mut out = String::with_capacity(ini.len() + 128);
    let mut inside = false;
    let mut done = false;
    for line in ini.split_inclusive('\n') {
        if line.trim_start().starts_with('[') {
            inside = line.trim() == SECTION;
            out.push_str(line);
            if inside && !done {
                if !line.ends_with('\n') {
                    out.push_str(nl);
                }
                out.push_str(wanted.as_deref().unwrap_or_default());
                done = true;
            }
        } else if !(inside && value_of(line).is_some()) {
            out.push_str(line);
        }
    }
    if !done && let Some(wanted) = wanted {
        if !out.is_empty() {
            if !out.ends_with('\n') {
                out.push_str(nl);
            }
            out.push_str(nl);
        }
        out.push_str(SECTION);
        out.push_str(nl);
        out.push_str(&wanted);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI: &str = "[A]\r\nPreferredAccessor=Other\r\n\r\n[/Script/SourceCodeAccess.SourceCodeAccessSettings]\r\nPreferredAccessor=Rider\r\n\r\n[B]\r\nk=v\r\n";

    fn engine(root: &Path) -> EngineInstall {
        EngineInstall {
            root: root.join("UE"),
            association: "Mine".into(),
            version: Some("5.7.4".into()),
            installed_build: true,
        }
    }

    /// An engine, and the plugin "built" for it.
    fn setup(root: &Path) -> (EngineInstall, Places) {
        let e = engine(root);
        let p = Places::of(&e, &root.join("Local")).unwrap();
        write_host(&p).unwrap();
        let bin = p.built().join("Binaries/Win64");
        for dir in [&bin, p.engine_modules.parent().unwrap()] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("UnrealEditor.modules"), r#"{"BuildId":"42"}"#).unwrap();
        }
        for ext in ["dll", "pdb"] {
            std::fs::write(bin.join(format!("UnrealEditor-{PLUGIN}.{ext}")), "x").unwrap();
        }
        (e, p)
    }

    fn settings(p: &Places) -> String {
        std::fs::read_to_string(&p.editor_settings).unwrap()
    }

    #[test]
    fn installs_then_puts_the_previous_editor_back() {
        let t = tempfile::tempdir().unwrap();
        let (e, p) = setup(t.path());
        std::fs::create_dir_all(p.editor_settings.parent().unwrap()).unwrap();
        std::fs::write(&p.editor_settings, INI).unwrap();
        assert!(!status_in(&e, Some(&p)).installed);

        install_in(&p).unwrap();
        // The only engine folder whose rules an installed engine compiles.
        assert!(
            p.plugin
                .ends_with("Engine/Plugins/Marketplace/FennecSourceCodeAccess")
        );
        let s = status_in(&e, Some(&p));
        assert!(s.installed && s.up_to_date && s.preferred);
        assert_eq!(settings(&p), INI.replace("=Rider", "=Fennec"));
        assert!(!p.host.exists());

        // Again (an update): the first choice is not forgotten.
        setup(t.path());
        install_in(&p).unwrap();
        remove_in(&p).unwrap();
        assert_eq!(settings(&p), INI);
        assert!(!p.plugin.exists());
        assert!(!status_in(&e, Some(&p)).preferred);
    }

    #[test]
    fn removing_respects_another_choice_made_since() {
        let t = tempfile::tempdir().unwrap();
        let (_, p) = setup(t.path());
        install_in(&p).unwrap();
        let vs = settings(&p).replace("=Fennec", "=VisualStudioCode");
        std::fs::write(&p.editor_settings, &vs).unwrap();
        remove_in(&p).unwrap();
        assert_eq!(settings(&p), vs);
    }

    #[test]
    fn a_failed_build_changes_nothing() {
        let t = tempfile::tempdir().unwrap();
        let (_, p) = setup(t.path());
        std::fs::remove_dir_all(p.built().join("Binaries")).unwrap();
        assert!(install_in(&p).is_err());
        assert!(!p.plugin.exists() && !p.plugin.with_extension("new").exists());
        assert!(!p.editor_settings.exists());
    }

    #[test]
    fn another_engine_build_needs_an_update() {
        let t = tempfile::tempdir().unwrap();
        let (e, p) = setup(t.path());
        install_in(&p).unwrap();
        std::fs::write(&p.engine_modules, r#"{"BuildId":"43"}"#).unwrap();
        let s = status_in(&e, Some(&p));
        assert!(s.installed && !s.up_to_date);
    }

    #[test]
    fn settings_text() {
        assert_eq!(get_value(INI).as_deref(), Some("Rider"));
        let none = set_value(INI, None);
        assert_eq!(get_value(&none), None);
        assert!(none.contains("[A]\r\nPreferredAccessor=Other"));
        // No section, no file.
        assert_eq!(
            set_value("[A]\nk=v", Some("Fennec")),
            format!("[A]\nk=v\n\n{SECTION}\nPreferredAccessor=Fennec\n")
        );
        assert_eq!(
            set_value("", Some("Fennec")),
            format!("{SECTION}\r\nPreferredAccessor=Fennec\r\n")
        );
    }

    #[test]
    fn utf16_settings_stay_utf16() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("EditorSettings.ini");
        let mut b = vec![0xff, 0xfe];
        b.extend("[A]\r\nk=é\r\n".encode_utf16().flat_map(u16::to_le_bytes));
        std::fs::write(&f, b).unwrap();
        let ini = read_ini(&f).unwrap();
        write_ini(&f, &ini, &set_value(&ini.text, Some("Fennec"))).unwrap();
        assert!(std::fs::read(&f).unwrap().starts_with(&[0xff, 0xfe]));
        let again = read_ini(&f).unwrap();
        assert!(again.text.contains("k=é"));
        assert_eq!(get_value(&again.text).as_deref(), Some("Fennec"));
    }

    #[test]
    fn a_source_engine_keeps_its_settings_and_ue4_is_refused() {
        let t = tempfile::tempdir().unwrap();
        let mut e = engine(t.path());
        e.installed_build = false;
        let p = Places::of(&e, t.path()).unwrap();
        assert!(p.editor_settings.starts_with(e.root.join("Engine/Saved")));
        e.version = Some("4.27.2".into());
        assert!(Places::of(&e, t.path()).is_err());
    }
}
