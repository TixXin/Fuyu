import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { esCandidates, findEverythingExe, resolveToolPaths } from "../../../plugins/v3/official/file-search/src/everything.ts";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../../plugins/v3/official/file-search/src/model.ts";
import {
  classifyWinget,
  installTools,
  lastMessage,
  wingetCandidates,
  wingetInstallArgs,
} from "../../../plugins/v3/official/file-search/src/winget.ts";

const PF = "PF";
const LA = "LA";
const env = { ProgramFiles: PF, LOCALAPPDATA: LA };
const autoExe = join(PF, "Everything", "Everything.exe");
const wingetLink = join(LA, "Microsoft", "WinGet", "Links", "es.exe");

function fakeHost(files, dirs = {}) {
  const set = new Set(files);
  return { env, exists: (path) => set.has(path), list: (dir) => dirs[dir] ?? [] };
}

const outcome = (patch) => ({ lines: [], code: 0, missing: false, timedOut: false, truncated: false, stderr: "", ...patch });

test("C193 a custom Everything path wins over the automatic one, as a file or as a portable folder", () => {
  const onD = "D:\\Tools\\Everything\\Everything.exe";
  const portable = join("E:\\Portable\\Everything");
  const portableExe = join(portable, "Everything64.exe");
  const portableEs = join(portable, "es.exe");
  const host = fakeHost([autoExe, onD, portableExe, portableEs]);

  assert.equal(findEverythingExe(host, ""), autoExe);
  assert.equal(findEverythingExe(host, onD), onD);
  assert.equal(findEverythingExe(host, portable), portableExe);
  assert.equal(findEverythingExe(host, "D:\\Nowhere\\Everything.exe"), autoExe);
  assert.equal(findEverythingExe(fakeHost([]), "D:\\Nowhere"), null);

  assert.deepEqual(esCandidates(portableExe, host, ""), [portableEs, "es.exe"]);
});

test("C193 a custom es.exe is tried first and a wrong one falls back to the automatic ones", () => {
  const customEs = join("D:\\cli", "es.exe");
  const host = fakeHost([autoExe, wingetLink, customEs]);
  assert.deepEqual(esCandidates(autoExe, host, customEs), [customEs, wingetLink, "es.exe"]);
  assert.deepEqual(esCandidates(autoExe, host, "D:\\cli"), [customEs, wingetLink, "es.exe"]);
  assert.deepEqual(esCandidates(autoExe, host, "D:\\missing\\es.exe"), [wingetLink, "es.exe"]);
  assert.deepEqual(esCandidates(autoExe, host, wingetLink), [wingetLink, "es.exe"]);
});

test("C193 es.exe left in the winget package folder is found when winget could not link it", () => {
  const packages = join(LA, "Microsoft", "WinGet", "Packages");
  const pkg = "voidtools.Everything.Cli_Microsoft.Winget.Source_8wekyb3d8bbwe";
  const packaged = join(packages, pkg, "es.exe");
  const host = fakeHost([autoExe, packaged], { [packages]: ["Other.Tool_x", pkg] });
  assert.deepEqual(esCandidates(autoExe, host, ""), [packaged, "es.exe"]);
});

test("C193 the settings page is told which file is used and when a custom path is wrong", () => {
  const onD = "D:\\Everything\\Everything.exe";
  const host = fakeHost([autoExe, onD, wingetLink]);

  assert.deepEqual(resolveToolPaths({ everything: "", es: "" }, host), {
    everything: { path: autoExe, custom: false, customMissing: false },
    es: { path: wingetLink, custom: false, customMissing: false },
  });
  assert.deepEqual(resolveToolPaths({ everything: onD, es: "D:\\nope\\es.exe" }, host), {
    everything: { path: onD, custom: true, customMissing: false },
    es: { path: wingetLink, custom: false, customMissing: true },
  });
  assert.deepEqual(resolveToolPaths({ everything: "X:\\gone", es: "" }, fakeHost([])), {
    everything: { path: null, custom: false, customMissing: true },
    es: { path: null, custom: false, customMissing: false },
  });
});

test("C193 path settings survive old configs and pasted quotes", () => {
  const old = normalizeSettings({ resultLimit: 100, showRecent: false });
  assert.equal(old.everythingPath, "");
  assert.equal(old.esPath, "");
  assert.equal(old.resultLimit, 100);

  const pasted = normalizeSettings({ everythingPath: '  "D:\\Apps\\Everything\\Everything.exe"  ', esPath: 42 });
  assert.equal(pasted.everythingPath, "D:\\Apps\\Everything\\Everything.exe");
  assert.equal(pasted.esPath, "");

  const kept = normalizeSettings({ showRecent: true }, { ...DEFAULT_SETTINGS, esPath: "D:\\es.exe" });
  assert.equal(kept.esPath, "D:\\es.exe");
  assert.equal(normalizeSettings({ esPath: "" }, kept).esPath, "");
});

test("C193 winget runs without prompts and is also looked up where Windows keeps its alias", () => {
  const args = wingetInstallArgs("everything");
  assert.deepEqual(args.slice(0, 4), ["install", "--id", "voidtools.Everything", "--exact"]);
  for (const flag of ["--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"]) {
    assert.ok(args.includes(flag), flag);
  }
  assert.ok(!args.includes("--scope"));
  assert.equal(wingetInstallArgs("es")[2], "voidtools.Everything.Cli");
  assert.deepEqual(wingetCandidates({ LOCALAPPDATA: LA }), ["winget", join(LA, "Microsoft", "WindowsApps", "winget.exe")]);
  assert.deepEqual(wingetCandidates({}), ["winget"]);
});

test("C193 winget exit codes become a reason the user can act on", () => {
  assert.deepEqual(classifyWinget(outcome({ code: 0 })), { ok: true });
  assert.deepEqual(classifyWinget(outcome({ code: 0x8a150061 })), { ok: true });
  assert.deepEqual(classifyWinget(outcome({ code: 0x8a150061 - 2 ** 32 })), { ok: true });
  assert.deepEqual(classifyWinget(outcome({ code: 0x8a15002b })), { ok: true });

  const declined = classifyWinget(outcome({ code: 0x8a150006, lines: ["Installer failed with exit code: 1223"] }));
  assert.equal(declined.ok, false);
  assert.equal(declined.failure, "cancelled");
  assert.equal(classifyWinget(outcome({ code: 0x8a150006, lines: ["Installer failed with exit code: 2"] })).failure, "installer");
  assert.equal(classifyWinget(outcome({ code: 0x8a150107 - 2 ** 32 })).failure, "network");
  assert.equal(classifyWinget(outcome({ code: 0x8a150014 })).failure, "not-found");
  assert.equal(classifyWinget(outcome({ code: 0x8a15010f })).failure, "policy");
  assert.equal(classifyWinget(outcome({ code: 0x8a150002 })).failure, "old-winget");
  assert.equal(classifyWinget(outcome({ code: null, timedOut: true })).failure, "timeout");

  const odd = classifyWinget(outcome({ code: 5, stderr: "Access is denied." }));
  assert.equal(odd.failure, "unknown");
  assert.equal(odd.code, 5);
  assert.equal(odd.detail, "Access is denied.");
});

test("C193 the failure detail is winget's last real sentence, not its progress bar", () => {
  const lines = ["Found Everything [voidtools.Everything] Version 1.4.1.1026", "安装程序哈希不匹配", "  ██████████▒▒▒▒  1.20 MB / 2.10 MB\r  -\r  \\\r", "100%", "  |  "];
  assert.equal(lastMessage({ lines, stderr: "" }), "安装程序哈希不匹配");
  assert.equal(lastMessage({ lines: ["  -  ", "█████"], stderr: "" }), "");
});

function fakeRun(script) {
  const calls = [];
  const run = async (command, args) => {
    calls.push([command, ...args].join(" "));
    const answer = script(command, args);
    return outcome(answer ?? {});
  };
  return { calls, run };
}

async function runInstall(script, targets) {
  const states = [];
  let started = 0;
  const { calls, run } = fakeRun(script);
  const final = await installTools({
    targets,
    winget: ["winget", "C:\\WindowsApps\\winget.exe"],
    run,
    start: async () => {
      started += 1;
    },
    emit: (state) => states.push(state),
    now: () => states.length + 1,
  });
  return { final, states, calls, started };
}

test("C193 one click installs Everything then es.exe, starts Everything and reports each step", async () => {
  const { final, states, calls, started } = await runInstall(
    (command) => (command === "winget" ? { missing: true, code: null } : {}),
    ["everything", "es"],
  );
  assert.deepEqual(
    states.map((state) => `${state.phase}:${state.step}/${state.total}`),
    ["checking:0/2", "everything:1/2", "es:2/2", "starting:2/2", "done:2/2"],
  );
  assert.equal(final.phase, "done");
  assert.equal(started, 1);
  assert.deepEqual(calls.map((call) => call.split(" ").slice(0, 4).join(" ")), [
    "winget --version",
    "C:\\WindowsApps\\winget.exe --version",
    "C:\\WindowsApps\\winget.exe install --id voidtools.Everything",
    "C:\\WindowsApps\\winget.exe install --id voidtools.Everything.Cli",
  ]);
  assert.ok(states.every((state, index) => index === 0 || state.at > states[index - 1].at));
});

test("C193 without winget nothing is installed and the user is sent to the download page", async () => {
  const { final, calls, started } = await runInstall(() => ({ missing: true, code: null }), ["everything", "es"]);
  assert.equal(final.phase, "no-winget");
  assert.equal(started, 0);
  assert.ok(calls.every((call) => call.endsWith("--version")));
});

test("C193 a failed install stops before the next package and keeps the reason", async () => {
  const { final, calls, started } = await runInstall(
    (_command, args) => (args.includes("voidtools.Everything") ? { code: 0x8a15010c, lines: ["Installation cancelled"] } : {}),
    ["everything", "es"],
  );
  assert.equal(final.phase, "failed");
  assert.equal(final.failure, "cancelled");
  assert.equal(final.step, 1);
  assert.equal(final.detail, "Installation cancelled");
  assert.equal(started, 0);
  assert.ok(!calls.some((call) => call.includes("voidtools.Everything.Cli")));
});

test("C193 when only es.exe is missing only es.exe is installed", async () => {
  const { states, calls } = await runInstall(() => ({}), ["es"]);
  assert.deepEqual(states.map((state) => state.phase), ["checking", "es", "starting", "done"]);
  assert.equal(calls.filter((call) => call.includes(" install ")).length, 1);
});
