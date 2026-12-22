import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";

const template = readFileSync(new URL("../../../src/desktop/tauri/windows/installer.nsi", import.meta.url), "utf8").replace(/\r\n/g, "\n");
const TIMEOUT_MS = 25000;
const APPROVED = "030000000000000000000000";

function findMakensis(t) {
  const candidates = [
    process.env.FUYU_MAKENSIS,
    process.env.LOCALAPPDATA && path.join(process.env.LOCALAPPDATA, "tauri", "NSIS", "makensis.exe"),
    "C:\\Program Files (x86)\\NSIS\\makensis.exe",
    "C:\\Program Files\\NSIS\\makensis.exe",
  ].filter(Boolean);
  const found = process.platform === "win32" ? candidates.find((candidate) => existsSync(candidate)) : undefined;
  if (!found && process.env.FUYU_REQUIRE_NSIS_TEST === "1") assert.fail("makensis.exe was not found");
  if (!found) t.skip("needs Windows and makensis.exe");
  return found;
}

function between(start, end) {
  const from = template.indexOf(start);
  const to = template.indexOf(end, from);
  assert.ok(from >= 0 && to > from, `installer.nsi no longer has ${start}`);
  return template.slice(from, to + end.length);
}

function pageLeaveReinstall() {
  const page = between("Function PageLeaveReinstall\n", "\nFunctionEnd");
  const dialog = 'MessageBox MB_ICONEXCLAMATION "$(unableToUninstall)"';
  assert.ok(page.includes(dialog));
  return page.replace(dialog, "SetErrorLevel 7").replace(/^( *)Abort$/gm, "$1!insertmacro LeavePage");
}

const readFlag = (flag, variable) => [
  `  \${GetOptions} $CMDLINE "${flag}" ${variable}`,
  "  ${IfNot} ${Errors}",
  `    StrCpy ${variable} 1`,
  "  ${EndIf}",
];

function script({ outFile, root, forget }) {
  return [
    "Unicode true",
    "RequestExecutionLevel user",
    "SetCompress off",
    "SilentInstall silent",
    "SilentUnInstall silent",
    'Name "FuyuAutostartTest"',
    `OutFile "${outFile}"`,
    'InstallDir "$TEMP\\fuyu-autostart-test-unused"',
    "!include MUI2.nsh",
    "!include LogicLib.nsh",
    "!include FileFunc.nsh",
    "!include WordFunc.nsh",
    '!define PRODUCTNAME "Fuyu"',
    '!define MAINBINARYNAME "fuyu"',
    `!define UNINSTKEY "${root}\\Uninstall"`,
    `!define MANUPRODUCTKEY "${root}\\Product"`,
    `!define RUNKEY "${root}\\Run"`,
    `!define STARTUPAPPROVEDKEY "${root}\\StartupApproved\\Run"`,
    "!macro ReadChoice window state",
    '  StrCpy ${state} "$Choice"',
    "!macroend",
    '!define /redef NSD_GetState "!insertmacro ReadChoice"',
    "Var PassiveMode",
    "Var UpdateMode",
    "Var WixMode",
    "Var ReinstallMode",
    "Var Choice",
    "Var Version",
    "Var NewDir",
    "Var Stop",
    "!macro LeavePage",
    "  ${If} $PassiveMode = 1",
    "    Return",
    "  ${EndIf}",
    "  Abort",
    "!macroend",
    between("; Fuyu: autostart-macros start", "; Fuyu: autostart-macros end"),
    pageLeaveReinstall(),
    "!insertmacro MUI_PAGE_INSTFILES",
    '!insertmacro MUI_LANGUAGE "English"',
    "Function .onInit",
    "  StrCpy $WixMode 0",
    ...readFlag("/P", "$PassiveMode"),
    '  ${GetOptions} $CMDLINE "/VERSION=" $Version',
    '  ${GetOptions} $CMDLINE "/CHOICE=" $Choice',
    '  ${GetOptions} $CMDLINE "/NEWDIR=" $NewDir',
    '  ${GetOptions} $CMDLINE "/STOP=" $Stop',
    "FunctionEnd",
    "Function un.onInit",
    ...readFlag("/UPDATE", "$UpdateMode"),
    ...readFlag("/REINSTALL", "$ReinstallMode"),
    "FunctionEnd",
    "Section Install",
    '  ${If} $Version != ""',
    "    StrCpy $R0 $Version",
    "    Call PageLeaveReinstall",
    "  ${EndIf}",
    '  ${If} $NewDir != ""',
    "    StrCpy $INSTDIR $NewDir",
    "  ${EndIf}",
    '  ${If} $Stop == "fail"',
    "    Abort",
    "  ${EndIf}",
    "  SetOutPath $INSTDIR",
    '  FileOpen $0 "$INSTDIR\\fuyu.exe" w',
    "  FileClose $0",
    '  WriteUninstaller "$INSTDIR\\uninstall.exe"',
    '  WriteRegStr HKCU "${MANUPRODUCTKEY}" "" $INSTDIR',
    '  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" "$\\"$INSTDIR\\uninstall.exe$\\""',
    "  !insertmacro RestoreAutostart",
    "SectionEnd",
    "Section Uninstall",
    '  ReadRegStr $9 HKCU "${UNINSTKEY}" "TestFailMode"',
    '  ${If} $9 == "cancel"',
    "    SetErrorLevel 1",
    "    Quit",
    "  ${EndIf}",
    '  ${If} $9 == "fail"',
    ...forget.map((line) => `  ${line}`),
    "    SetErrorLevel 2",
    "    Quit",
    "  ${EndIf}",
    '  Delete "$INSTDIR\\fuyu.exe"',
    ...forget,
    "SectionEnd",
    "",
  ].join("\n").replace(/\n/g, "\r\n");
}

const FORGET_NOW = ["  !insertmacro ForgetAutostart"];
const FORGET_IN_RELEASED_VERSIONS = ["  ${If} $UpdateMode <> 1", '    DeleteRegValue HKCU "${RUNKEY}" "${PRODUCTNAME}"', "  ${EndIf}"];

test("launch at startup survives upgrades and reinstalls, and only a real uninstall removes it", { timeout: 120000 }, (t) => {
  const makensis = findMakensis(t);
  if (!makensis) return;
  const work = mkdtempSync(path.join(os.tmpdir(), "fuyu-nsis-autostart-"));
  const root = `Software\\FuyuNsisAutostartTest-${process.pid}`;
  const reg = (...args) => spawnSync("reg.exe", args, { encoding: "utf8", windowsHide: true });
  const read = (key, name) => {
    const found = reg("query", `HKCU\\${root}\\${key}`, "/v", name);
    return found.status === 0 ? /REG_\w+\s+(.*?)\r?\n/.exec(found.stdout)[1] : null;
  };
  const run = (exe, ...args) => {
    const result = spawnSync(exe, args, { timeout: TIMEOUT_MS, windowsHide: true, windowsVerbatimArguments: true });
    assert.equal(result.error, undefined);
    return result.status;
  };
  const build = (name, forget) => {
    const source = path.join(work, `${name}.nsi`);
    const outFile = path.join(work, `${name}.exe`);
    writeFileSync(source, script({ outFile, root, forget }));
    const compiled = spawnSync(makensis, ["/V2", source], { encoding: "utf8", timeout: TIMEOUT_MS });
    assert.equal(compiled.status, 0, compiled.stdout + compiled.stderr);
    assert.doesNotMatch(compiled.stdout + compiled.stderr, /RestoreAutostartOnAbort/, "MUI must call the cancel hook");
    return outFile;
  };

  try {
    const setup = build("new", FORGET_NOW);
    const setups = { "released uninstaller": build("released", FORGET_IN_RELEASED_VERSIONS), "new uninstaller": setup };
    let round = 0;
    const start = (previous, command = (dir) => `"${dir}\\fuyu.exe" --autostart`) => {
      reg("delete", `HKCU\\${root}`, "/f");
      const dir = path.join(work, `Fuyu ${(round += 1)}`);
      assert.equal(run(previous, `/D=${dir}`), 0);
      const value = command(dir);
      if (value) {
        assert.equal(reg("add", `HKCU\\${root}\\Run`, "/v", "Fuyu", "/d", value, "/f").status, 0);
        assert.equal(read("Run", "Fuyu"), value);
        reg("add", `HKCU\\${root}\\StartupApproved\\Run`, "/v", "Fuyu", "/t", "REG_BINARY", "/d", APPROVED, "/f");
      }
      return { dir, value };
    };
    const startup = () => ({ run: read("Run", "Fuyu"), approved: read("StartupApproved\\Run", "Fuyu") });

    for (const [name, previous] of Object.entries(setups)) {
      for (const [flow, args] of Object.entries({
        "upgrade, uninstall first": ["/VERSION=1", "/CHOICE=1"],
        "upgrade, install over": ["/VERSION=1", "/CHOICE=0"],
        "downgrade, uninstall first": ["/VERSION=-1", "/CHOICE=1"],
        "passive reinstall": ["/VERSION=0", "/CHOICE=0", "/P"],
      })) {
        const { dir, value } = start(previous);
        assert.equal(run(setup, ...args, `/D=${dir}`), 0, `${flow}, ${name}`);
        assert.deepEqual(startup(), { run: value, approved: APPROVED }, `${flow}, ${name}`);
      }
    }

    const off = start(setup, () => null);
    assert.equal(run(setup, "/VERSION=1", "/CHOICE=1", `/D=${off.dir}`), 0);
    assert.deepEqual(startup(), { run: null, approved: null }, "startup was off and must stay off");

    const newDir = path.join(work, "moved");
    const moved = start(setup);
    assert.equal(run(setup, "/VERSION=1", "/CHOICE=1", `/NEWDIR=${newDir}`, `/D=${moved.dir}`), 0);
    assert.equal(startup().run, `"${newDir}\\fuyu.exe" --autostart`, "the entry must follow the new folder");

    const other = start(setup, () => '"C:\\Other\\fuyu.exe" --autostart');
    assert.equal(run(setup, "/VERSION=1", "/CHOICE=1", `/NEWDIR=${newDir}`, `/D=${other.dir}`), 0);
    assert.equal(startup().run, other.value, "an entry for another copy is left as it was");

    for (const [mode, expectedExit] of [["cancel", 2], ["fail", 7]]) {
      const targetDir = path.join(work, `aborted-${mode}`);
      const aborted = start(setup);
      assert.equal(reg("add", `HKCU\\${root}\\Uninstall`, "/v", "TestFailMode", "/d", mode, "/f").status, 0);
      assert.equal(run(setup, "/VERSION=1", "/CHOICE=1", `/D=${targetDir}`), expectedExit, `old uninstaller ${mode}`);
      assert.equal(existsSync(path.join(targetDir, "fuyu.exe")), false, `new folder must not be installed on ${mode}`);
      assert.equal(existsSync(path.join(aborted.dir, "fuyu.exe")), true, `old exe stays on ${mode}`);
      assert.deepEqual(startup(), { run: aborted.value, approved: APPROVED }, `autostart path must keep old folder on ${mode}`);
    }

    for (const mode of ["cancel", "fail"]) {
      for (const stop of ["", "/STOP=fail"]) {
        const label = `passive, old uninstaller ${mode}${stop && ", then the install fails"}`;
        const targetDir = path.join(work, `passive-${mode}${stop && "-stopped"}`);
        const passive = start(setup);
        assert.equal(reg("add", `HKCU\\${root}\\Uninstall`, "/v", "TestFailMode", "/d", mode, "/f").status, 0);
        run(setup, "/P", "/VERSION=1", "/CHOICE=1", ...(stop ? [stop] : []), `/D=${targetDir}`);
        assert.equal(existsSync(path.join(targetDir, "fuyu.exe")), !stop, label);
        assert.equal(startup().run, stop ? passive.value : `"${targetDir}\\fuyu.exe" --autostart`, label);
      }
    }

    const stopped = start(setup);
    assert.equal(run(setup, "/VERSION=1", "/CHOICE=1", "/STOP=fail", `/NEWDIR=${path.join(work, "stopped")}`, `/D=${stopped.dir}`), 2);
    assert.equal(existsSync(path.join(stopped.dir, "fuyu.exe")), false);
    assert.deepEqual(startup(), { run: stopped.value, approved: APPROVED }, "an install that fails after the old version is gone keeps the entry");

    const occupied = path.join(work, "occupied");
    mkdirSync(occupied);
    writeFileSync(path.join(occupied, "fuyu.exe"), "");
    const gone = start(setup);
    assert.equal(run(setup, "/VERSION=1", "/CHOICE=1", `/D=${occupied}`), 7);
    assert.equal(existsSync(path.join(gone.dir, "fuyu.exe")), false);
    assert.equal(startup().run, `"${occupied}\\fuyu.exe" --autostart`, "with the old copy gone the entry must start the one that is left");

    const updated = start(setup);
    assert.equal(run(path.join(updated.dir, "uninstall.exe"), "/UPDATE", `_?=${updated.dir}`), 0);
    assert.deepEqual(startup(), { run: updated.value, approved: APPROVED }, "an update keeps both values");

    const chosen = start(setup);
    assert.equal(run(setup, "/VERSION=0", "/CHOICE=0", `/D=${chosen.dir}`), 0);
    assert.deepEqual(startup(), { run: null, approved: null }, "choosing Uninstall in the installer is a real uninstall");

    const removed = start(setup);
    assert.equal(run(path.join(removed.dir, "uninstall.exe"), `_?=${removed.dir}`), 0);
    assert.deepEqual(startup(), { run: null, approved: null }, "a real uninstall leaves nothing behind");
  } finally {
    reg("delete", `HKCU\\${root}`, "/f");
    rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test("the template wires the autostart macros to the real Windows keys", () => {
  assert.match(template, /^!define RUNKEY "Software\\Microsoft\\Windows\\CurrentVersion\\Run"$/m);
  assert.match(template, /^!define STARTUPAPPROVEDKEY "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run"$/m);
  assert.ok(between("Section Install\n", "\nSectionEnd").includes("!insertmacro RestoreAutostart"));
  assert.ok(between("Section Uninstall\n", "\nSectionEnd").includes("!insertmacro ForgetAutostart"));
  const cancelHook = template.indexOf("!define MUI_CUSTOMFUNCTION_ABORT RestoreAutostartOnAbort");
  assert.ok(cancelHook > 0 && cancelHook < template.indexOf("!insertmacro MUI_LANGUAGE"), "MUI reads the cancel hook when the languages are added");
});
