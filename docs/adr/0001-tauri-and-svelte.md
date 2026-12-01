# ADR-0001: Tauri 2 + Svelte 5 for the shell and UI

Status: accepted (2026-12-01)

## Context

Fennec must idle under 150 MB and start in under a second, while offering a pleasant, modern UI and a code viewer.

## Decision

Tauri 2 (Rust backend) with a Svelte 5 + TypeScript frontend built by Vite. No UI component library. CodeMirror 6 is lazy-loaded only when a file is opened. The RAM budget is measured over the whole process tree, WebView2 children included.

## Consequences

- WebView2 costs roughly 80-120 MB on Windows; the frontend must stay lean (virtualized console, batched IPC, dynamic imports).
- A native Rust UI (egui, Slint) would idle at 40-60 MB but makes a polished UI and a code viewer much more expensive to build. Rejected.
- The Rust core lives in Tauri-free crates so it is testable with plain `cargo test`.
