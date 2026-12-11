//! Finding the engine a `.uproject` uses.
//!
//! Order: `EngineAssociation` as a registered source/custom build (HKCU
//! `Builds`, name or GUID) -> launcher install (HKLM, `LauncherInstalled.dat`)
//! -> `Install.ini` on Linux/macOS -> an engine tree containing the project.

use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineInstall {
    /// Folder that contains `Engine/`.
    pub root: PathBuf,
    pub association: String,
    pub version: Option<String>,
    /// Binary distribution (launcher or custom installed build): no Debug config.
    pub installed_build: bool,
}

impl EngineInstall {
    pub fn from_root(root: PathBuf, association: &str) -> Option<Self> {
        if !root.join("Engine").join("Build").is_dir() {
            return None;
        }
        let version = std::fs::read_to_string(root.join("Engine/Build/Build.version"))
            .ok()
            .and_then(|s| parse_build_version(&s));
        let installed_build = root.join("Engine/Build/InstalledBuild.txt").exists();
        Some(Self {
            root,
            association: association.to_string(),
            version,
            installed_build,
        })
    }

    pub fn description(&self) -> String {
        match (&self.version, self.association.is_empty()) {
            (Some(v), false) if !self.association.contains(v.as_str()) => {
                format!("{} ({v})", self.association)
            }
            (Some(v), true) => v.clone(),
            _ if !self.association.is_empty() => self.association.clone(),
            _ => self.root.display().to_string(),
        }
    }
}

/// Where an engine comes from, for what to tell about its debug symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    /// Installed by the Epic Games Launcher (its symbols are an option).
    Launcher,
    /// Built from source in place.
    Source,
    /// An installed build made by someone (BuildGraph), not the launcher.
    CustomInstalled,
}

/// The engine's own PDB file that tells whether it has debug symbols.
pub const SYMBOLS_PROBE: &str = "Engine/Binaries/Win64/UnrealEditor-Core.pdb";

impl EngineInstall {
    /// Launcher installs have an `.egstore` folder and are associated by
    /// version (`5.5`); other installed builds are custom ones.
    pub fn kind(&self) -> EngineKind {
        if !self.installed_build {
            EngineKind::Source
        } else if self.root.join(".egstore").is_dir() || is_launcher_association(&self.association)
        {
            EngineKind::Launcher
        } else {
            EngineKind::CustomInstalled
        }
    }

    /// The engine has its PDB files (launcher: the "Editor symbols for
    /// debugging" option; a build: made with symbols).
    pub fn has_symbols(&self) -> bool {
        self.root.join(SYMBOLS_PROBE).is_file()
    }

    /// Names this build of the engine: its folder and its version (a
    /// launcher update is another build).
    pub fn build_key(&self) -> String {
        format!(
            "{}@{}",
            self.root.display(),
            self.version.as_deref().unwrap_or("?")
        )
    }
}

/// `5.5`, `UE_5.5`, `4.27`: how the launcher names its engines.
fn is_launcher_association(association: &str) -> bool {
    let v = association.trim_start_matches("UE_");
    let mut parts = v.split('.');
    let digits =
        |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    digits(parts.next()) && digits(parts.next()) && parts.next().is_none()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BuildVersion {
    major_version: u32,
    minor_version: u32,
    patch_version: u32,
}

pub fn parse_build_version(json: &str) -> Option<String> {
    let v: BuildVersion = serde_json::from_str(json).ok()?;
    Some(format!(
        "{}.{}.{}",
        v.major_version, v.minor_version, v.patch_version
    ))
}

/// `LauncherInstalled.dat` entries: `UE_5.3` -> install location.
pub fn parse_launcher_installed(json: &str) -> Vec<(String, PathBuf)> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Entry {
        app_name: String,
        install_location: PathBuf,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct File {
        installation_list: Vec<Entry>,
    }
    serde_json::from_str::<File>(json)
        .map(|f| {
            f.installation_list
                .into_iter()
                .map(|e| (e.app_name, e.install_location))
                .collect()
        })
        .unwrap_or_default()
}

/// `[Installations]` section of `~/.config/Epic/UnrealEngine/Install.ini`.
pub fn parse_install_ini(ini: &str) -> Vec<(String, PathBuf)> {
    let mut in_section = false;
    let mut out = Vec::new();
    for line in ini.lines().map(str::trim) {
        if line.starts_with('[') {
            in_section = line.eq_ignore_ascii_case("[Installations]");
        } else if in_section && let Some((k, v)) = line.split_once('=') {
            out.push((k.trim().to_string(), PathBuf::from(v.trim())));
        }
    }
    out
}

/// Registered engines as `(association, root)` from every source on this OS.
pub fn registered_engines() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        use winreg::RegKey;
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Epic Games\Unreal Engine\Builds")
        {
            for (name, value) in k.enum_values().flatten() {
                out.push((name, PathBuf::from(value.to_string())));
            }
        }
        if let Ok(k) =
            RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\EpicGames\Unreal Engine")
        {
            for ver in k.enum_keys().flatten() {
                if let Ok(dir) = k
                    .open_subkey(&ver)
                    .and_then(|s| s.get_value::<String, _>("InstalledDirectory"))
                {
                    out.push((ver, PathBuf::from(dir)));
                }
            }
        }
        if let Ok(s) = std::fs::read_to_string(
            r"C:\ProgramData\Epic\UnrealEngineLauncher\LauncherInstalled.dat",
        ) {
            for (app, dir) in parse_launcher_installed(&s) {
                out.push((app.trim_start_matches("UE_").to_string(), dir));
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let ini = PathBuf::from(home).join(".config/Epic/UnrealEngine/Install.ini");
            if let Ok(s) = std::fs::read_to_string(ini) {
                out.extend(parse_install_ini(&s));
            }
        }
    }
    out
}

/// Normalizes `{GUID}` / `GUID` so both spellings match.
fn same_association(a: &str, b: &str) -> bool {
    let t = |s: &str| s.trim_matches(['{', '}']).to_ascii_lowercase();
    t(a) == t(b)
}

pub fn locate(
    association: &str,
    project_dir: &Path,
    registered: &[(String, PathBuf)],
) -> Option<EngineInstall> {
    if !association.is_empty() {
        for (name, root) in registered {
            if same_association(name, association)
                && let Some(e) = EngineInstall::from_root(root.clone(), association)
            {
                return Some(e);
            }
        }
        // A relative or absolute path written by hand.
        let as_path = project_dir.join(association);
        if let Some(e) = EngineInstall::from_root(as_path, association) {
            return Some(e);
        }
    }
    // Project inside an engine source tree (empty association).
    project_dir
        .ancestors()
        .skip(1)
        .find_map(|dir| EngineInstall::from_root(dir.to_path_buf(), association))
}

/// The engine whose `Engine/Binaries` holds `exe` (an editor Fennec
/// attaches to), among `known` (`(association, root)`, the project's
/// engine first). Case and `/` vs `\` ignored.
pub fn engine_of_executable(exe: &Path, known: &[(String, PathBuf)]) -> Option<EngineInstall> {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
        s.strip_prefix(r"\\?\")
            .unwrap_or(&s)
            .trim_end_matches('\\')
            .to_string()
    };
    let exe = norm(exe);
    known.iter().find_map(|(association, root)| {
        let binaries = format!("{}\\engine\\binaries\\", norm(root));
        exe.starts_with(&binaries)
            .then(|| EngineInstall::from_root(root.clone(), association))
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_engine(root: &Path, installed: bool) {
        std::fs::create_dir_all(root.join("Engine/Build")).unwrap();
        std::fs::write(
            root.join("Engine/Build/Build.version"),
            r#"{"MajorVersion":5,"MinorVersion":7,"PatchVersion":4,"Changelist":0}"#,
        )
        .unwrap();
        if installed {
            std::fs::write(root.join("Engine/Build/InstalledBuild.txt"), "").unwrap();
        }
    }

    #[test]
    fn parses_sources() {
        assert_eq!(
            parse_build_version(r#"{"MajorVersion":5,"MinorVersion":7,"PatchVersion":4}"#)
                .as_deref(),
            Some("5.7.4")
        );
        let dat = r#"{"InstallationList":[{"InstallLocation":"C:\\Program Files\\Epic Games\\UE_5.5","NamespaceId":"ue","ItemId":"x","ArtifactId":"x","AppVersion":"5.5.4","AppName":"UE_5.5"}]}"#;
        assert_eq!(
            parse_launcher_installed(dat),
            vec![(
                "UE_5.5".into(),
                PathBuf::from(r"C:\Program Files\Epic Games\UE_5.5")
            )]
        );
        let ini =
            "[Other]\na=b\n[Installations]\n{ABCD-1234}=/opt/UnrealEngine\n5.4 = /home/me/UE_5.4\n";
        assert_eq!(parse_install_ini(ini).len(), 2);
    }

    #[test]
    fn locates_named_custom_build() {
        let t = tempfile::tempdir().unwrap();
        let engine = t.path().join("Powerz/Engine/Windows");
        fake_engine(&engine, true);
        let reg = vec![("Powerz_UE5.7".to_string(), engine.clone())];
        let e = locate("Powerz_UE5.7", &t.path().join("Game"), &reg).unwrap();
        assert_eq!(e.root, engine);
        assert_eq!(e.version.as_deref(), Some("5.7.4"));
        assert!(e.installed_build);
        assert_eq!(e.description(), "Powerz_UE5.7 (5.7.4)");
    }

    #[test]
    fn guid_with_or_without_braces() {
        let t = tempfile::tempdir().unwrap();
        fake_engine(t.path(), false);
        let reg = vec![(
            "{0A1B2C3D-0000-1111-2222-333344445555}".to_string(),
            t.path().to_path_buf(),
        )];
        assert!(locate("0A1B2C3D-0000-1111-2222-333344445555", t.path(), &reg).is_some());
    }

    #[test]
    fn empty_association_uses_enclosing_engine_tree() {
        let t = tempfile::tempdir().unwrap();
        fake_engine(t.path(), false);
        let project = t.path().join("Samples/Lyra");
        std::fs::create_dir_all(&project).unwrap();
        let e = locate("", &project, &[]).unwrap();
        assert_eq!(e.root, t.path());
        assert!(!e.installed_build);
    }

    #[test]
    fn engine_kind_and_symbols() {
        let t = tempfile::tempdir().unwrap();
        // Launcher: installed, associated by version.
        let launcher = t.path().join("UE_5.5");
        fake_engine(&launcher, true);
        let e = EngineInstall::from_root(launcher.clone(), "5.5").unwrap();
        assert_eq!(e.kind(), EngineKind::Launcher);
        assert!(!e.has_symbols());
        std::fs::create_dir_all(launcher.join("Engine/Binaries/Win64")).unwrap();
        std::fs::write(launcher.join(SYMBOLS_PROBE), "").unwrap();
        assert!(e.has_symbols());
        // Launcher recognised by its manifest folder whatever the name.
        let egs = t.path().join("Other");
        fake_engine(&egs, true);
        std::fs::create_dir_all(egs.join(".egstore")).unwrap();
        let e = EngineInstall::from_root(egs, "{0A1B-2C3D}").unwrap();
        assert_eq!(e.kind(), EngineKind::Launcher);
        // Custom installed build: installed, registered by GUID or name.
        let custom = t.path().join("Powerz");
        fake_engine(&custom, true);
        let e = EngineInstall::from_root(custom.clone(), "Powerz_UE5.7").unwrap();
        assert_eq!(e.kind(), EngineKind::CustomInstalled);
        assert!(!e.has_symbols());
        assert_eq!(e.build_key(), format!("{}@5.7.4", custom.display()));
        // Source build: not installed.
        let source = t.path().join("Source");
        fake_engine(&source, false);
        let e = EngineInstall::from_root(source, "{0A1B-2C3D}").unwrap();
        assert_eq!(e.kind(), EngineKind::Source);
        assert!(is_launcher_association("UE_4.27"));
        assert!(!is_launcher_association("5"));
        assert!(!is_launcher_association("5.7.4"));
    }

    #[test]
    fn unknown_association_is_none() {
        let t = tempfile::tempdir().unwrap();
        assert!(locate("UE_9.9", t.path(), &[]).is_none());
    }

    #[test]
    fn the_engine_of_an_editor_is_found_by_its_folder() {
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("UE_5.5");
        let b = t.path().join("Powerz");
        fake_engine(&a, true);
        fake_engine(&b, true);
        let known = vec![
            ("5.5".to_string(), a.clone()),
            ("Powerz_UE5.7".to_string(), b.clone()),
        ];
        let exe = b.join("Engine/Binaries/Win64/UnrealEditor.exe");
        let found = engine_of_executable(&exe, &known).unwrap();
        assert_eq!(found.root, b);
        assert_eq!(found.association, "Powerz_UE5.7");
        // Other case and slashes.
        let upper = PathBuf::from(
            a.join(r"engine\binaries\win64\UnrealEditor-Win64-DebugGame.exe")
                .to_string_lossy()
                .to_uppercase()
                .replace('\\', "/"),
        );
        assert_eq!(engine_of_executable(&upper, &known).unwrap().root, a);
        // Not under an engine's binaries.
        let elsewhere = t.path().join("Game/Binaries/Win64/Game.exe");
        assert!(engine_of_executable(&elsewhere, &known).is_none());
        assert!(
            engine_of_executable(
                &t.path()
                    .join("UE_5.5x/Engine/Binaries/Win64/UnrealEditor.exe"),
                &known
            )
            .is_none()
        );
    }
}
