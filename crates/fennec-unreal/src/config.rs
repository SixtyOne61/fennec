//! Enabling Python Remote Execution in a project, for editor sessions started
//! outside Fennec (ADR-0004). Only done after the user confirms.

use serde_json::{Map, Value};
use std::path::Path;

const PLUGIN: &str = "PythonScriptPlugin";
const SECTION: &str = "[/Script/PythonScriptPlugin.PythonScriptPluginSettings]";
const KEY: &str = "bRemoteExecution";

/// Whether the project already enables the plugin and the setting.
pub fn remote_execution_enabled(project_file: &Path) -> bool {
    let root = project_file.parent().unwrap_or(Path::new("."));
    let plugin = std::fs::read_to_string(project_file)
        .ok()
        .and_then(|s| crate::project::UProject::parse(&s).ok())
        .is_some_and(|u| u.plugin_enabled(PLUGIN));
    let ini = std::fs::read_to_string(root.join("Config/DefaultEngine.ini")).unwrap_or_default();
    plugin
        && ini_value(&ini)
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

fn ini_value(ini: &str) -> Option<String> {
    let mut inside = false;
    for line in ini.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == SECTION;
        } else if inside
            && let Some(v) = line
                .strip_prefix(KEY)
                .and_then(|r| r.trim_start().strip_prefix('='))
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// Adds `{"Name": "PythonScriptPlugin", "Enabled": true}` to the `.uproject`,
/// keeping key order and Unreal's tab indentation.
pub fn enable_plugin_in_uproject(json: &str) -> Result<String, serde_json::Error> {
    let mut v: Value = serde_json::from_str(json)?;
    let obj = v.as_object_mut().expect("uproject is an object");
    let plugins = obj
        .entry("Plugins")
        .or_insert_with(|| Value::Array(Vec::new()));
    if let Value::Array(list) = plugins {
        match list.iter_mut().find(|p| p["Name"] == PLUGIN) {
            Some(p) => p["Enabled"] = Value::Bool(true),
            None => {
                let mut p = Map::new();
                p.insert("Name".into(), Value::from(PLUGIN));
                p.insert("Enabled".into(), Value::Bool(true));
                list.push(Value::Object(p));
            }
        }
    }
    let mut out = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b"\t");
    let mut ser = serde_json::Serializer::with_formatter(&mut out, fmt);
    serde::Serialize::serialize(&v, &mut ser)?;
    Ok(String::from_utf8(out).expect("utf-8 json"))
}

/// Sets `bRemoteExecution=True` in `DefaultEngine.ini` text.
pub fn enable_in_default_engine_ini(ini: &str) -> String {
    let nl = if ini.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out: Vec<String> = Vec::new();
    let mut inside = false;
    let mut found_section = false;
    let mut done = false;
    for line in ini.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            if inside && !done {
                out.push(format!("{KEY}=True"));
                done = true;
            }
            inside = t == SECTION;
            found_section |= inside;
        } else if inside && t.starts_with(KEY) && t[KEY.len()..].trim_start().starts_with('=') {
            out.push(format!("{KEY}=True"));
            done = true;
            continue;
        }
        out.push(line.to_string());
    }
    if inside && !done {
        out.push(format!("{KEY}=True"));
    } else if !found_section {
        if out.last().is_some_and(|l| !l.trim().is_empty()) {
            out.push(String::new());
        }
        out.push(SECTION.to_string());
        out.push(format!("{KEY}=True"));
    }
    let mut s = out.join(nl);
    s.push_str(nl);
    s
}

/// Writes both changes to the project on disk.
pub fn enable_remote_execution(project_file: &Path) -> std::io::Result<()> {
    let bad = |e: serde_json::Error| std::io::Error::new(std::io::ErrorKind::InvalidData, e);
    let uproject = std::fs::read_to_string(project_file)?;
    let ini_path = project_file
        .parent()
        .unwrap_or(Path::new("."))
        .join("Config/DefaultEngine.ini");
    let ini = std::fs::read_to_string(&ini_path).unwrap_or_default();
    let new_uproject = enable_plugin_in_uproject(&uproject).map_err(bad)?;
    let new_ini = enable_in_default_engine_ini(&ini);
    std::fs::write(project_file, new_uproject)?;
    if let Some(dir) = ini_path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(ini_path, new_ini)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_plugin_keeping_order_and_tabs() {
        let src = "{\n\t\"FileVersion\": 3,\n\t\"EngineAssociation\": \"Powerz_UE5.7\",\n\t\"Plugins\": [\n\t\t{\n\t\t\t\"Name\": \"ModelingToolsEditorMode\",\n\t\t\t\"Enabled\": true\n\t\t}\n\t]\n}";
        let out = enable_plugin_in_uproject(src).unwrap();
        assert!(out.starts_with("{\n\t\"FileVersion\": 3,\n\t\"EngineAssociation\""));
        assert!(out.contains("\t\t\t\"Name\": \"PythonScriptPlugin\",\n\t\t\t\"Enabled\": true"));
        assert_eq!(enable_plugin_in_uproject(&out).unwrap(), out, "idempotent");
    }

    #[test]
    fn creates_plugins_array_or_enables_disabled_entry() {
        let out = enable_plugin_in_uproject(r#"{"FileVersion":3}"#).unwrap();
        assert!(out.contains("PythonScriptPlugin"));
        let out = enable_plugin_in_uproject(
            r#"{"Plugins":[{"Name":"PythonScriptPlugin","Enabled":false}]}"#,
        )
        .unwrap();
        assert!(out.contains("\"Enabled\": true"));
    }

    #[test]
    fn ini_section_appended_inserted_or_replaced() {
        let a = enable_in_default_engine_ini("[/Script/Engine.Engine]\r\nFoo=1\r\n");
        assert_eq!(
            a,
            "[/Script/Engine.Engine]\r\nFoo=1\r\n\r\n[/Script/PythonScriptPlugin.PythonScriptPluginSettings]\r\nbRemoteExecution=True\r\n"
        );
        let b = enable_in_default_engine_ini(
            "[/Script/PythonScriptPlugin.PythonScriptPluginSettings]\nbDeveloperMode=True\n[Other]\nX=1\n",
        );
        assert!(b.contains("bDeveloperMode=True\nbRemoteExecution=True\n[Other]"));
        let c = enable_in_default_engine_ini(
            "[/Script/PythonScriptPlugin.PythonScriptPluginSettings]\nbRemoteExecution=False\n",
        );
        assert_eq!(
            c,
            "[/Script/PythonScriptPlugin.PythonScriptPluginSettings]\nbRemoteExecution=True\n"
        );
        assert_eq!(ini_value(&c).as_deref(), Some("True"));
    }

    #[test]
    fn writes_project_files() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("Game.uproject");
        std::fs::write(&f, r#"{"FileVersion":3,"EngineAssociation":"5.7"}"#).unwrap();
        assert!(!remote_execution_enabled(&f));
        enable_remote_execution(&f).unwrap();
        assert!(remote_execution_enabled(&f));
    }
}
