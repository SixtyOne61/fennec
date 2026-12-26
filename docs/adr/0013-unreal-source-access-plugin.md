# ADR-0013: Fennec is Unreal's source code editor through an engine plugin it builds itself

Status: accepted (2026-12-26)

## Context

The Unreal editor opens code (double-click on a C++ class, "Open Source Code", a Blueprint's native function) through the `ISourceCodeAccessor` chosen in Editor Preferences > Source Code. There is no "custom command": only a plugin can add an entry. A plugin DLL works with one build of the engine (`BuildId`), so a prebuilt one cannot be shipped for custom engines.

Fennec stays read-only: code is written by an agent, often outside Fennec. Being Unreal's source code editor means showing the right file at the right line, not editing it.

## Decision

- The plugin's sources (`integrations/unreal/FennecSourceCodeAccess`) are embedded in `fennec.exe`. Settings > Modules > Unreal Engine builds them for the open project's engine in a throwaway project under `%LOCALAPPDATA%\Fennec\unreal`, then copies the result into the engine. Nothing is written in the user's project or its Perforce workspace.
- It is installed in **`Engine/Plugins/Marketplace`**. On an installed engine, UnrealBuildTool uses precompiled rules for `Engine/Plugins` and compiles rules only for that folder. In `Plugins/Developer` (where Epic's accessors are) every C++ project of the engine stops building: "Expecting to find a type to be declared in a module rules named 'FennecSourceCodeAccess' in 'UE5Rules'". Both places were tried on 5.7.4.
- Fennec then writes `PreferredAccessor=Fennec` in the engine's `EditorSettings.ini`, and keeps the previous value in the plugin's folder: Remove puts it back, unless another editor was chosen since.
- Install and remove are refused while any Unreal editor runs: it locks the DLL and rewrites its settings.
- The plugin only runs `fennec.exe --project <uproject> --line N --column M <file>` (`fennec.exe` found through the installer's `InstallLocation`). The protocol is the command line, so plugin and app are updated separately.

## Consequences

- To do once per engine, and again after an engine update (Fennec compares the `BuildId` and the sources and says so).
- Needs a C++ toolchain, which an Unreal C++ project needs anyway, and write access to the engine folder.
- The portable `fennec.exe` is not found by the plugin: the installer is needed.
- Unreal Engine 5 only.
