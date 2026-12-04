# Explain entry points

Status: ready-for-agent
Type: task
Blocked by: 11

Spec: "Interface", "Model" (3b). Written ahead; reviewed when 3a ships.

## Acceptance

- Viewer context menu: "Explain this symbol" (symbol under the cursor, or the enclosing one) and "Explain this file". C++ and C# files get both; other text files get "Explain this file" only.
- A ✨ button on each Problems row and on console lines recognized as errors (UBT, MSBuild, Unreal log).
- Palette commands for the three actions. No default keybinding.
- When the module is on but the explanations option is off (users coming from v0.7), the first action shows a single button (not shown with a custom endpoint set: nothing to download) "Download the explanation model (size)" in the panel, which checks the option.
- Texts in en and fr. Frontend tests for menu availability per file type and the download prompt.

## Comments

2026-12-04, triage: ready once 11 is resolved. Added the custom endpoint case to the download prompt. The model download itself goes through the 3a `sync_ai(true)` path.
