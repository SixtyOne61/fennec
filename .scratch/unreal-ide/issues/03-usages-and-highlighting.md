# Find usages, shader and ini highlighting

Status: ready-for-human

## Answer

Shift+F12, or the viewer's context menu, runs the text search on the whole word: the index has no references (ADR-0005). Comments and strings match too; Blueprints do not. HLSL (`.usf`, `.ush`, `.hlsl`) and Unreal `.ini` modes are in `app/src/lib/unrealModes.ts`.
