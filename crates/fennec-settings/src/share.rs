//! Sharing settings: "Export settings" and "Import settings".
//!
//! The shared file has the format of `settings.toml`, less what belongs to
//! one machine ([`MachineOnly`], the Explorer entry, the MCP server). Those
//! are dropped on import too, so a hand-written file or a whole
//! `settings.toml` cannot set them. A file may hold only some sections or
//! keys: the others keep their local value.

use crate::{AgentPreset, EditorPreset, Settings, SettingsError, default_keybindings};
use toml::{Table, Value};

/// `[general]` keys that are never shared: one is a registry entry, the
/// other opens a pipe to other programs.
const MACHINE_ONLY_GENERAL: &[&str] = &["context_menu", "mcp"];

const SECTIONS: &[&str] = &[
    "general",
    "notifications",
    "files",
    "keybindings",
    "modules",
];

/// Module settings that are never shared (the caller knows the modules).
#[derive(Debug, Clone, Copy, Default)]
pub struct MachineOnly<'a> {
    /// Whole modules, their on/off state included.
    pub modules: &'a [&'a str],
    /// (module, key).
    pub keys: &'a [(&'a str, &'a str)],
}

/// The text of the file to share.
pub fn export(settings: &Settings, machine: MachineOnly) -> Result<String, SettingsError> {
    let mut table = Table::try_from(settings)?;
    strip(&mut table, machine);
    Ok(toml::to_string_pretty(&table)?)
}

/// `local` with the values of the shared file `text` on top.
pub fn import(
    local: &Settings,
    text: &str,
    machine: MachineOnly,
) -> Result<Settings, SettingsError> {
    let mut shared: Table = toml::from_str(text.trim_start_matches('\u{feff}'))?;
    if !SECTIONS.iter().any(|s| shared.contains_key(*s)) {
        return Err(SettingsError::NotSettings);
    }
    strip(&mut shared, machine);
    let mut merged = Table::try_from(local)?;
    overlay(&mut merged, shared);
    Ok(merged.try_into()?)
}

/// The custom commands `new` would run that `old` does not have: the user
/// must see them before accepting a file written by someone else.
pub fn new_commands(old: &Settings, new: &Settings) -> Vec<String> {
    let (o, n) = (&old.general, &new.general);
    let mut commands = Vec::new();
    if n.external_editor != o.external_editor
        && (n.external_editor.preset == EditorPreset::Custom
            || n.external_editor.command != o.external_editor.command)
    {
        commands.push(n.external_editor.command.clone());
    }
    if n.external_agent != o.external_agent
        && (n.external_agent.preset == AgentPreset::Custom
            || n.external_agent.command != o.external_agent.command)
    {
        commands.push(n.external_agent.command.clone());
    }
    commands.retain(|c| !c.trim().is_empty());
    commands
}

fn strip(table: &mut Table, machine: MachineOnly) {
    if let Some(Value::Table(general)) = table.get_mut("general") {
        general.retain(|k, _| !MACHINE_ONLY_GENERAL.contains(&k));
    }
    if let Some(Value::Table(keys)) = table.get_mut("keybindings") {
        // Actions of another version would show as rows without a name.
        let known = default_keybindings();
        keys.retain(|action, _| known.contains_key(action));
    }
    if let Some(Value::Table(modules)) = table.get_mut("modules") {
        modules.retain(|id, _| !machine.modules.contains(&id));
        for (id, key) in machine.keys {
            if let Some(Value::Table(module)) = modules.get_mut(*id) {
                module.remove(*key);
            }
        }
    }
}

/// Tables merge key by key; anything else (lists included) is replaced.
fn overlay(base: &mut Table, top: Table) {
    for (key, value) in top {
        match (base.get_mut(&key), value) {
            (Some(Value::Table(b)), Value::Table(t)) => overlay(b, t),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MACHINE: MachineOnly = MachineOnly {
        modules: &["ai"],
        keys: &[("debug", "extra_natvis")],
    };

    fn module(settings: &mut Settings, id: &str, json: serde_json::Value) {
        settings
            .modules
            .insert(id.into(), json.as_object().unwrap().clone());
    }

    #[test]
    fn exported_settings_come_back_on_another_machine() {
        let mut a = Settings::default();
        a.general.theme = "dark".into();
        a.files.exclude = vec!["Content/Movies/".into()];
        a.keybindings.insert("build".into(), "F7".into());
        module(
            &mut a,
            "debug",
            serde_json::json!({"enabled": true, "stop_on_ensure": false, "extra_natvis": "C:/me/a.natvis"}),
        );
        module(&mut a, "ai", serde_json::json!({"enabled": true}));
        a.general.mcp = true;
        a.general.context_menu = false;

        let text = export(&a, MACHINE).unwrap();
        for local in ["mcp", "context_menu", "extra_natvis", "modules.ai"] {
            assert!(!text.contains(local), "{local} in:\n{text}");
        }

        let mut b = Settings::default();
        module(
            &mut b,
            "debug",
            serde_json::json!({"enabled": false, "extra_natvis": "D:/b.natvis"}),
        );
        let got = import(&b, &text, MACHINE).unwrap();
        assert_eq!(got.general.theme, "dark");
        assert_eq!(got.files, a.files);
        assert_eq!(got.keybindings, a.keybindings);
        assert!(!got.general.mcp && got.general.context_menu);
        assert_eq!(
            serde_json::Value::from(got.modules["debug"].clone()),
            serde_json::json!({"enabled": true, "stop_on_ensure": false, "extra_natvis": "D:/b.natvis"})
        );
        assert!(!got.modules.contains_key("ai"));
    }

    #[test]
    fn machine_only_values_of_a_file_are_ignored() {
        let text = "[general]\nmcp = true\ncontext_menu = false\n[modules.ai]\nenabled = true\n";
        let local = Settings::default();
        assert_eq!(import(&local, text, MACHINE).unwrap(), local);
    }

    #[test]
    fn a_partial_file_keeps_the_rest() {
        let mut local = Settings::default();
        local.general.theme = "dark".into();
        local.keybindings.insert("stop".into(), "F2".into());
        let text = "\u{feff}[keybindings]\nbuild = \"F7\"\nnot_an_action = \"F1\"\n";
        let got = import(&local, text, MACHINE).unwrap();
        let mut expected = local.clone();
        expected.keybindings.insert("build".into(), "F7".into());
        assert_eq!(got, expected);
    }

    #[test]
    fn other_files_are_refused() {
        let local = Settings::default();
        let import = |text| import(&local, text, MACHINE);
        assert!(matches!(
            import("[package]\nname = \"x\"\n"),
            Err(SettingsError::NotSettings)
        ));
        assert!(matches!(import("{ json }"), Err(SettingsError::Toml(_))));
        assert!(matches!(
            import("[files]\nexclude = 3\n"),
            Err(SettingsError::Toml(_))
        ));
    }

    #[test]
    fn new_custom_commands_are_listed() {
        let old = Settings::default();
        let mut new = old.clone();
        new.general.theme = "dark".into();
        new.general.external_editor.preset = EditorPreset::Rider;
        assert!(new_commands(&old, &new).is_empty());
        new.general.external_agent.preset = AgentPreset::Custom;
        new.general.external_agent.command = "agent.exe {contextFile}".into();
        assert_eq!(new_commands(&old, &new), ["agent.exe {contextFile}"]);
        assert!(new_commands(&new, &new).is_empty());
        // A command already there, but not in use, starts to be used.
        let mut idle = new.clone();
        idle.general.external_agent.preset = AgentPreset::None;
        assert_eq!(new_commands(&idle, &new).len(), 1);
    }
}
