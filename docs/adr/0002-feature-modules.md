# ADR-0002: Feature modules that can be toggled at runtime

Status: accepted (2026-12-01)

## Context

Users must be able to disable whole features (Unreal support, .NET support, later AI) and tune each one, and a disabled feature must cost nothing.

## Decision

A small core (project opening, process runner, console, Problems, settings) plus feature modules. Each module has a manifest (id, name, description, default_enabled, dependencies, JSON settings schema) and `activate` / `deactivate` hooks. Settings live in `settings.toml` under `[modules.<id>]`; the Settings UI is generated from the schema. Frontend module code is loaded with dynamic `import()` only when enabled. Heavy modules can also be compiled out with Cargo features.

Project types are modules: `unreal` and `dotnet` each contribute a `ProjectProvider`. `unreal` does not depend on `dotnet`: UnrealBuildTool runs on the engine's bundled .NET through `Build.bat`.

## Consequences

- Adding CMake, Cargo or npm later is a new module implementing `ProjectProvider`.
- Module dependencies are declared and resolved at activation (needed later: `ai` depends on `index`).
