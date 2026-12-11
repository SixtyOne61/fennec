import { describe, expect, it } from "vitest";
import { filterProcesses, processGroup } from "./debugAttach";
import type { DebugProcess } from "./ipc";

function p(pid: number, name: string, extra: Partial<DebugProcess> = {}): DebugProcess {
  return { pid, name, path: null, title: null, editor: false, project: false, ...extra };
}

// As the backend orders them: the project's code, the editors, the rest.
const LIST = [
  p(7, "UnrealEditor.exe", { editor: true, project: true, title: "Bastion - Unreal Editor" }),
  p(8, "Bastion.exe", { project: true, title: "Bastion (64-bit Development PCD3D_SM6)" }),
  p(2, "UnrealEditor.exe", { editor: true, title: "Other - Unreal Editor" }),
  p(3, "chrome.exe", { title: "Unreal Engine docs - Google Chrome" }),
  p(5, "Code.exe"),
  p(1234, "notepad.exe", { title: "notes.txt - Notepad" }),
];

const pids = (list: DebugProcess[]) => list.map((x) => x.pid);

describe("attach picker", () => {
  it("keeps the backend's order without a query", () => {
    expect(pids(filterProcesses(LIST, ""))).toEqual([7, 8, 2, 3, 5, 1234]);
    expect(pids(filterProcesses(LIST, "  "))).toEqual([7, 8, 2, 3, 5, 1234]);
  });

  it("groups: the project's code, then the editors, then the rest", () => {
    expect(LIST.map(processGroup)).toEqual([0, 0, 1, 2, 2, 2]);
  });

  it("filters by name and window title, the first groups staying first", () => {
    // "unreal" is in the editors' names and in Chrome's title.
    expect(pids(filterProcesses(LIST, "unreal"))).toEqual([7, 2, 3]);
    expect(pids(filterProcesses(LIST, "bastion"))).toEqual([7, 8]);
    expect(pids(filterProcesses(LIST, "notes"))).toEqual([1234]);
  });

  it("matches a subsequence", () => {
    expect(pids(filterProcesses(LIST, "ntpad"))).toEqual([1234]);
    expect(filterProcesses(LIST, "zzz")).toEqual([]);
  });

  it("finds a PID by its digits", () => {
    expect(pids(filterProcesses(LIST, "123"))).toEqual([1234]);
    expect(pids(filterProcesses(LIST, "8"))).toEqual([8]);
  });

  it("puts the better matches first within a group", () => {
    const list = [p(1, "xcodex.exe"), p(2, "code.exe")];
    expect(pids(filterProcesses(list, "code"))).toEqual([2, 1]);
  });
});
