import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";

const TEMPLATE_PATH = new URL("../../../src/desktop/tauri/windows/installer.nsi", import.meta.url);
const MACRO_START = "; Fuyu: busy-file-macros start";
const MACRO_END = "; Fuyu: busy-file-macros end";
const INSTALLER_TIMEOUT_MS = 25000;

function sha256(filePath) {
  return createHash("sha256").update(readFileSync(filePath)).digest("hex");
}

function findMakensis() {
  if (process.env.FUYU_MAKENSIS && existsSync(process.env.FUYU_MAKENSIS)) {
    return process.env.FUYU_MAKENSIS;
  }
  const probe = spawnSync("where.exe", ["makensis.exe"], { encoding: "utf8" });
  if (probe.status === 0) {
    const first = probe.stdout.split(/\r?\n/).map((line) => line.trim()).find(Boolean);
    if (first && existsSync(first)) return first;
  }
  const candidates = [
    process.env.LOCALAPPDATA ? path.join(process.env.LOCALAPPDATA, "tauri", "NSIS", "makensis.exe") : null,
    "C:\\Program Files (x86)\\NSIS\\makensis.exe",
    "C:\\Program Files\\NSIS\\makensis.exe",
  ].filter(Boolean);
  return candidates.find((candidate) => existsSync(candidate)) ?? null;
}

function extractBusyFileMacros(template) {
  const start = template.indexOf(MACRO_START);
  const end = template.indexOf(MACRO_END);
  assert.ok(start >= 0 && end > start, `Expected ${MACRO_START} ... ${MACRO_END} in src/desktop/tauri/windows/installer.nsi`);
  return template.slice(start, end + MACRO_END.length);
}

function makePayloadExe(destPath, tag) {
  const pingExe = path.join(process.env.SystemRoot || "C:\\Windows", "System32", "ping.exe");
  assert.ok(existsSync(pingExe), `Expected Windows ping.exe at ${pingExe}`);
  copyFileSync(pingExe, destPath);
  const existing = readFileSync(destPath);
  const suffix = Buffer.from(`\nFUYU_NSIS_TEST_${tag}\n`, "utf8");
  writeFileSync(destPath, Buffer.concat([existing, suffix]));
  return sha256(destPath);
}

function buildTestInstaller(makensis, macros, workDir, name, cliSrc, markerSrc) {
  const nsiPath = path.join(workDir, `${name}.nsi`);
  const outFile = path.join(workDir, `${name}.exe`);
  const script = [
    "Unicode true",
    "RequestExecutionLevel user",
    "SetCompress off",
    `Name "FuyuBusyTest-${name}"`,
    `OutFile "${outFile}"`,
    'InstallDir "$TEMP\\fuyu-busy-test-unused"',
    "!include LogicLib.nsh",
    "!include FileFunc.nsh",
    "Var PassiveMode",
    "Var UpdateMode",
    "Var ReinstallMode",
    macros,
    "Function .onInit",
    '  ${GetOptions} $CMDLINE "/P" $PassiveMode',
    "  ${IfNot} ${Errors}",
    "    StrCpy $PassiveMode 1",
    "  ${EndIf}",
    '  ${GetOptions} $CMDLINE "/UPDATE" $UpdateMode',
    "  ${IfNot} ${Errors}",
    "    StrCpy $UpdateMode 1",
    "  ${EndIf}",
    "FunctionEnd",
    "Function un.onInit",
    '  ${GetOptions} $CMDLINE "/P" $PassiveMode',
    "  ${IfNot} ${Errors}",
    "    StrCpy $PassiveMode 1",
    "  ${EndIf}",
    '  ${GetOptions} $CMDLINE "/UPDATE" $UpdateMode',
    "  ${IfNot} ${Errors}",
    "    StrCpy $UpdateMode 1",
    "  ${EndIf}",
    '  ${GetOptions} $CMDLINE "/REINSTALL" $ReinstallMode',
    "  ${IfNot} ${Errors}",
    "    StrCpy $ReinstallMode 1",
    "  ${EndIf}",
    "FunctionEnd",
    "Section Install",
    "  SetOutPath $INSTDIR",
    '  !insertmacro CleanupOldBusyFiles "$INSTDIR\\bin"',
    '  CreateDirectory "$INSTDIR\\bin"',
    '  CreateDirectory "$INSTDIR\\plugins-v3"',
    `  !insertmacro InstallResource "bin\\fuyu.exe" "${cliSrc}"`,
    `  !insertmacro InstallResource "plugins-v3\\marker.txt" "${markerSrc}"`,
    '  WriteUninstaller "$INSTDIR\\uninstall.exe"',
    "  ${If} ${RebootFlag}",
    '    FileOpen $0 "$INSTDIR\\reboot-flag.txt" w',
    '    FileWrite $0 "1"',
    "    FileClose $0",
    "  ${EndIf}",
    "  ${If} $PassiveMode = 1",
    "    SetAutoClose true",
    "  ${EndIf}",
    "SectionEnd",
    "Section Uninstall",
    '  !insertmacro CleanupOldBusyFilesOnUninstall "$INSTDIR\\bin"',
    '  !insertmacro UninstallResource "bin\\fuyu.exe"',
    '  !insertmacro UninstallResource "plugins-v3\\marker.txt"',
    '  Delete "$INSTDIR\\uninstall.exe"',
    '  RMDir /REBOOTOK "$INSTDIR\\bin"',
    '  RMDir /REBOOTOK "$INSTDIR\\plugins-v3"',
    '  RMDir /REBOOTOK "$INSTDIR"',
    "  ${If} $PassiveMode = 1",
    "  ${OrIf} $UpdateMode = 1",
    "    SetAutoClose true",
    "  ${EndIf}",
    "SectionEnd",
    "",
  ].join("\r\n");
  writeFileSync(nsiPath, script, "utf8");
  const compiled = spawnSync(makensis, ["/V2", nsiPath], { encoding: "utf8", timeout: 30000 });
  assert.equal(compiled.status, 0, `makensis failed (${compiled.status}): ${compiled.stdout}\n${compiled.stderr}`);
  assert.ok(existsSync(outFile), `Expected compiled installer at ${outFile}`);
  return outFile;
}

function runInstaller(exePath, args) {
  const result = spawnSync(exePath, args, { encoding: "utf8", timeout: INSTALLER_TIMEOUT_MS, windowsHide: true });
  assert.equal(result.error, undefined, `Process ${exePath} ${args.join(" ")} failed or timed out: ${result.error?.message}`);
  return result;
}

function isAlive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

async function startBusyProcess(exePath) {
  const child = spawn(exePath, ["-n", "999999", "127.0.0.1"], { stdio: "ignore", windowsHide: true });
  await new Promise((resolve) => setTimeout(resolve, 400));
  assert.equal(child.exitCode, null, `Expected busy process ${exePath} to stay running`);
  assert.ok(child.pid && isAlive(child.pid), `Expected pid ${child.pid} to be alive`);
  return child;
}

async function stopProcess(child) {
  if (!child || child.exitCode !== null) return;
  try {
    child.kill("SIGKILL");
  } catch {
    return;
  }
  const deadline = Date.now() + 5000;
  while (Date.now() < deadline && isAlive(child.pid)) {
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
}

function listOldFiles(binDir) {
  if (!existsSync(binDir)) return [];
  return readdirSync(binDir).filter((name) => name.toLowerCase().endsWith(".old")).sort();
}

test("real NSIS installer replaces locked bin\\fuyu.exe across passive, silent, multi-lock and uninstall flows", async (t) => {
  if (process.platform !== "win32") {
    t.skip("requires Windows to compile and execute NSIS installers");
    return;
  }
  const makensis = findMakensis();
  if (!makensis) {
    if (process.env.FUYU_REQUIRE_NSIS_TEST === "1") {
      assert.fail("makensis.exe was not found on PATH or in %LOCALAPPDATA%\\tauri\\NSIS");
    }
    t.skip("makensis.exe is not installed on this machine");
    return;
  }

  const template = readFileSync(TEMPLATE_PATH, "utf8").replace(/\r\n/g, "\n");
  const macros = extractBusyFileMacros(template);
  const workDir = mkdtempSync(path.join(os.tmpdir(), "fuyu-nsis-busy-"));
  const spawned = [];

  try {
    const payloadsDir = path.join(workDir, "payloads");
    mkdirSync(payloadsDir, { recursive: true });
    const cliV1 = path.join(payloadsDir, "fuyu-v1.exe");
    const cliV2 = path.join(payloadsDir, "fuyu-v2.exe");
    const cliV3 = path.join(payloadsDir, "fuyu-v3.exe");
    const markerV1 = path.join(payloadsDir, "marker-v1.txt");
    const markerV2 = path.join(payloadsDir, "marker-v2.txt");
    const markerV3 = path.join(payloadsDir, "marker-v3.txt");
    const hashV1 = makePayloadExe(cliV1, "V1");
    const hashV2 = makePayloadExe(cliV2, "V2");
    const hashV3 = makePayloadExe(cliV3, "V3");
    writeFileSync(markerV1, "v1\n");
    writeFileSync(markerV2, "v2\n");
    writeFileSync(markerV3, "v3\n");

    const setupV1 = buildTestInstaller(makensis, macros, workDir, "setup-v1", cliV1, markerV1);
    const setupV2 = buildTestInstaller(makensis, macros, workDir, "setup-v2", cliV2, markerV2);
    const setupV3 = buildTestInstaller(makensis, macros, workDir, "setup-v3", cliV3, markerV3);

    const installDir = path.join(workDir, "install-root");
    const binDir = path.join(installDir, "bin");
    const binExe = path.join(binDir, "fuyu.exe");
    const markerDest = path.join(installDir, "plugins-v3", "marker.txt");

    assert.equal(runInstaller(setupV1, ["/S", `/D=${installDir}`]).status, 0);
    assert.equal(sha256(binExe), hashV1);
    assert.equal(readFileSync(markerDest, "utf8"), "v1\n");
    assert.deepEqual(listOldFiles(binDir), []);

    assert.equal(runInstaller(setupV2, ["/S", `/D=${installDir}`]).status, 0);
    assert.equal(sha256(binExe), hashV2);
    assert.equal(readFileSync(markerDest, "utf8"), "v2\n");
    assert.deepEqual(listOldFiles(binDir), []);

    assert.equal(runInstaller(setupV1, ["/S", `/D=${installDir}`]).status, 0);
    assert.equal(sha256(binExe), hashV1);

    const procV1 = await startBusyProcess(binExe);
    spawned.push(procV1);

    const passiveUpdate = runInstaller(setupV2, ["/P", "/UPDATE", `/D=${installDir}`]);
    assert.equal(passiveUpdate.status, 0, "passive /P /UPDATE should succeed while bin\\fuyu.exe is locked");
    assert.equal(sha256(binExe), hashV2, "bin\\fuyu.exe should be updated to v2");
    assert.equal(readFileSync(markerDest, "utf8"), "v2\n");
    assert.ok(!existsSync(path.join(installDir, "reboot-flag.txt")), "rotating locked bin\\fuyu.exe must not trigger NSIS reboot prompt");
    assert.ok(isAlive(procV1.pid), "existing locked process must not be killed");
    assert.deepEqual(listOldFiles(binDir), ["fuyu.exe.old"]);
    assert.equal(sha256(path.join(binDir, "fuyu.exe.old")), hashV1);

    const procV2 = await startBusyProcess(binExe);
    spawned.push(procV2);

    const doubleLocked = runInstaller(setupV3, ["/S", `/D=${installDir}`]);
    assert.equal(doubleLocked.status, 0, "silent install should fall back to numbered .old when .old is also locked");
    assert.equal(sha256(binExe), hashV3, "bin\\fuyu.exe should be updated to v3");
    assert.ok(isAlive(procV1.pid), "v1 process should remain alive");
    assert.ok(isAlive(procV2.pid), "v2 process should remain alive");
    assert.deepEqual(listOldFiles(binDir), ["fuyu.exe.1.old", "fuyu.exe.old"]);
    assert.equal(sha256(path.join(binDir, "fuyu.exe.1.old")), hashV2);

    await stopProcess(procV1);
    await stopProcess(procV2);

    const cleanAfterExit = runInstaller(setupV3, ["/S", `/D=${installDir}`]);
    assert.equal(cleanAfterExit.status, 0);
    assert.equal(sha256(binExe), hashV3);
    assert.deepEqual(listOldFiles(binDir), [], "all unlocked .old leftovers should be cleaned on next install");

    const procV3 = await startBusyProcess(binExe);
    spawned.push(procV3);

    const uninstaller = path.join(installDir, "uninstall.exe");
    const lockedUninstall = runInstaller(uninstaller, ["/S", `_?=${installDir}`]);
    assert.equal(lockedUninstall.status, 0, "uninstall should succeed while bin\\fuyu.exe is locked");
    assert.ok(!existsSync(binExe), "bin\\fuyu.exe should be moved aside during uninstall");
    assert.ok(!existsSync(markerDest), "other resources should be removed during uninstall");
    assert.ok(isAlive(procV3.pid), "locked process should remain alive during uninstall");
    assert.deepEqual(listOldFiles(binDir), ["fuyu.exe.old"]);

    await stopProcess(procV3);

    const reinstallDir = path.join(workDir, "reinstall-flow");
    const reinstallBin = path.join(reinstallDir, "bin", "fuyu.exe");
    assert.equal(runInstaller(setupV1, ["/S", `/D=${reinstallDir}`]).status, 0);
    const procReinstall = await startBusyProcess(reinstallBin);
    spawned.push(procReinstall);
    assert.equal(runInstaller(path.join(reinstallDir, "uninstall.exe"), ["/REINSTALL", "/S", `_?=${reinstallDir}`]).status, 0);
    assert.equal(runInstaller(setupV2, ["/S", `/D=${reinstallDir}`]).status, 0);
    assert.equal(sha256(reinstallBin), hashV2, "reinstall after /REINSTALL uninstall should write v2");
    assert.ok(isAlive(procReinstall.pid), "locked process should remain alive across reinstall");
    assert.deepEqual(listOldFiles(path.join(reinstallDir, "bin")), ["fuyu.exe.old"]);
    await stopProcess(procReinstall);

    const cleanDir = path.join(workDir, "clean-uninstall");
    assert.equal(runInstaller(setupV1, ["/S", `/D=${cleanDir}`]).status, 0);
    writeFileSync(path.join(cleanDir, "bin", "fuyu.exe.old"), "stale");
    const cleanUninstall = runInstaller(path.join(cleanDir, "uninstall.exe"), ["/S", `_?=${cleanDir}`]);
    assert.equal(cleanUninstall.status, 0);
    assert.ok(!existsSync(path.join(cleanDir, "bin")), "unlocked bin\\ and leftover .old should be completely removed on uninstall");
  } finally {
    for (const child of spawned) {
      await stopProcess(child);
    }
    rmSync(workDir, { recursive: true, force: true });
  }
});
