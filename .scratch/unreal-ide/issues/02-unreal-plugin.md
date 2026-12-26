# Unreal plugin and its install button

Status: ready-for-human

## Answer

See ADR-0013. `crates/fennec-unreal/src/source_access.rs` holds the installation, `app/src/modules/unreal/SourceAccess.svelte` the settings.

Checked on a mirror of the 5.7.4 engine (junctions): build, install, status, remove from the app; a C++ project still builds with the plugin installed; the editor, headless, picks the `Fennec` accessor and starts `fennec.exe` with the right file and line. Not checked: the double-click in the editor's windows, a source-built engine.
