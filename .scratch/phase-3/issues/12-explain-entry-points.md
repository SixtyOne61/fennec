# Explain entry points

Status: done
Type: task
Blocked by: none (11 done)

Spec: "Interface", "Model" (3b). Written ahead; reviewed when 3a ships.

## Acceptance

- Viewer context menu: "Explain this symbol" (symbol under the cursor, or the enclosing one) and "Explain this file". C++ and C# files get both; other text files get "Explain this file" only.
- A ✨ button on each Problems row and on console lines recognized as errors (UBT, MSBuild, Unreal log).
- Palette commands for the three actions. No default keybinding.
- When the module is on but the explanations option is off (users coming from v0.7), the first action shows a single button (not shown with a custom endpoint set: nothing to download) "Download the explanation model (size)" in the panel, which checks the option.
- Texts in en and fr. Frontend tests for menu availability per file type and the download prompt.

## Answer

Done on 2026-12-04.

- **When the entries show**: the `ai` module on and the project indexed (`explainAvailable()`: the context comes from the index). The Explanations option may be off: the action then opens the panel on the offer below.
- **Viewer**: right-click in the code opens a menu (`openCodeMenu` in `FileViewer.svelte`) with "Explain this symbol" (the definition at the clicked line, or the one around it: the backend takes the innermost definition at that line) and "Explain this file". `viewerTargets` (`lib/explainEntries.ts`) gives both for C++ and C# (`c cc cpp cxx h hh hpp hxx inl ipp cs`), the file only for other text files, nothing outside the project (an engine header: the backend reads project files only). With a selection the menu also has Copy, since it replaces the webview's own menu; with no entry the webview's menu stays.
- **✨ buttons**: on each Problems row (next to the details chevron), and on console lines of level error or fatal (`isErrorLine`), whatever printed them (UBT, MSBuild, Unreal log). A problem is sent as `file(line): severity code: message` plus its assets and log lines (`problemText`), so the backend finds the location; a console line with a problem sends that problem, else its text.
- **Palette**: `explain_symbol` (cursor line), `explain_file` (active tab), `explain_error` (selected problem), enabled only when they apply. Listed with an empty key in `default_keybindings`, so they can be bound in Settings; no default key.
- **Option off** (users coming from v0.7): the request is not sent; the panel opens on a new `off` state with one button, "Download the explanation model (2.5 GB)" (size from the install status), which checks the option (the 3a `sync_ai(true)` path). With a custom endpoint set, nothing to download: the button reads "Turn on explanations". The state then becomes `waitingModel` (download progress, or the install error) and the request goes by itself once the feature is ready. An `explanationsOff` reply (option unchecked meanwhile) also leads to the offer. The panel shows in these two states even though the option is off; otherwise it is still hidden with the option off.
- **Texts** in en and fr.
- **Tests** (all 330 pass, `svelte-check` clean): menu per file type and outside the project, error lines, problem text, the offer states and the button label (size, custom endpoint, nothing to download), and server-side renders of the panel for the download prompt, the custom endpoint and the wait.

### Not done here

- Checked through tests and server-side renders, not seen in the running app.

## Comments

2026-12-04, triage: ready once 11 is resolved. Added the custom endpoint case to the download prompt. The model download itself goes through the 3a `sync_ai(true)` path.
