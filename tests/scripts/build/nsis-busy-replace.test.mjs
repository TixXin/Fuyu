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

function requireMakensis(t) {
  if (process.platform !== "win32") {
    t.skip("requires Windows to compile and execute NSIS installers");
    return null;
  }
  const probe = spawnSync("where.exe", ["makensis.exe"], { encoding: "utf8" });
  const fromPath = probe.status === 0 ? probe.stdout.split(/\r?\n/).map((line) => line.trim()).find((line) => line && existsSync(line)) : null;
  const candidates = [
    process.env.FUYU_MAKENSIS,
    fromPath,
    process.env.LOCALAPPDATA ? path.join(process.env.LOCALAPPDATA, "tauri", "NSIS", "makensis.exe") : null,
    "C:\\Program Files (x86)\\NSIS\\makensis.exe",
    "C:\\Program Files\\NSIS\\makensis.exe",
  ].filter(Boolean);
  const makensis = candidates.find((candidate) => existsSync(candidate)) ?? null;
  if (!makensis) {
    if (process.env.FUYU_REQUIRE_NSIS_TEST === "1") assert.fail("makensis.exe was not found on PATH or in %LOCALAPPDATA%\\tauri\\NSIS");
    t.skip("makensis.exe is not installed on this machine");
    return null;
  }
  return makensis;
}

function extractBusyFileMacros() {
  const template = readFileSync(TEMPLATE_PATH, "utf8").replace(/\r\n/g, "\n");
  const start = template.indexOf(MACRO_START);
  const end = template.indexOf(MACRO_END);
  assert.ok(start >= 0 && end > start, `Expected ${MACRO_START} ... ${MACRO_END} in src/desktop/tauri/windows/installer.nsi`);
  return template.slice(start, end + MACRO_END.length);
}

function makePayloadExe(destPath, tag) {
  const pingExe = path.join(process.env.SystemRoot || "C:\\Windows", "System32", "ping.exe");
  assert.ok(existsSync(pingExe), `Expected Windows ping.exe at ${pingExe}`);
  copyFileSync(pingExe, destPath);
  writeFileSync(destPath, Buffer.concat([readFileSync(destPath), Buffer.from(`\nFUYU_NSIS_TEST_${tag}\n`, "utf8")]));
  return sha256(destPath);
}

function compileInstallerScript(makensis, macros, workDir, name, { cliTarget = "bin\\fuyu.exe", cliSrc = null, markerSrc, uninstallCliTarget = cliTarget }) {
  const nsiPath = path.join(workDir, `${name}.nsi`);
  const outFile = path.join(workDir, `${name}.exe`);
  const optFlag = (flag, varName) => [
    `  \${GetOptions} $CMDLINE "${flag}" ${varName}`,
    `  \${IfNot} \${Errors}`,
    `    StrCpy ${varName} 1`,
    "  ${EndIf}",
  ];
  const lines = [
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
    ...optFlag("/P", "$PassiveMode"),
    ...optFlag("/UPDATE", "$UpdateMode"),
    "FunctionEnd",
    "Function .onInstSuccess",
    "  ${If} $PassiveMode = 1",
    "  ${OrIf} ${Silent}",
    '    FileOpen $0 "$INSTDIR\\inst-success.txt" w',
    '    FileWrite $0 "1"',
    "    FileClose $0",
    "  ${EndIf}",
    "FunctionEnd",
    "Function un.onInit",
    ...optFlag("/P", "$PassiveMode"),
    ...optFlag("/UPDATE", "$UpdateMode"),
    ...optFlag("/REINSTALL", "$ReinstallMode"),
    "FunctionEnd",
    "Section Install",
    "  SetOutPath $INSTDIR",
    '  !insertmacro CleanupOldBusyFiles "$INSTDIR\\bin"',
    '  CreateDirectory "$INSTDIR\\bin"',
    '  CreateDirectory "$INSTDIR\\plugins-v3"',
    ...(cliSrc && cliTarget ? [`  !insertmacro InstallResource "${cliTarget}" "${cliSrc}"`] : []),
    `  !insertmacro InstallResource "plugins-v3\\marker.txt" "${markerSrc}"`,
    '  WriteUninstaller "$INSTDIR\\uninstall.exe"',
    "  ${If} ${RebootFlag}",
    '    FileOpen $0 "$INSTDIR\\reboot-flag.txt" w',
    '    FileWrite $0 "1"',
    "    FileClose $0",
    "  ${EndIf}",
    '  ${If} $PassiveMode = 1',
    "    SetAutoClose true",
    "  ${EndIf}",
    "SectionEnd",
    "Section Uninstall",
    '  !insertmacro CleanupOldBusyFiles "$INSTDIR\\bin"',
    ...(uninstallCliTarget ? [`  !insertmacro UninstallResource "${uninstallCliTarget}"`] : []),
    '  !insertmacro UninstallResource "plugins-v3\\marker.txt"',
    '  Delete "$INSTDIR\\inst-success.txt"',
    '  Delete "$INSTDIR\\uninstall.exe"',
    '  RMDir "$INSTDIR\\bin"',
    '  RMDir "$INSTDIR\\plugins-v3"',
    '  RMDir "$INSTDIR"',
    "  ${If} $PassiveMode = 1",
    "  ${OrIf} $UpdateMode = 1",
    "    SetAutoClose true",
    "  ${EndIf}",
    "SectionEnd",
    "",
  ];
  writeFileSync(nsiPath, lines.join("\r\n"), "utf8");
  const compiled = spawnSync(makensis, ["/V2", nsiPath], { encoding: "utf8", timeout: 30000 });
  return { compiled, outFile };
}

function prepareVersions(makensis, macros, workDir) {
  const payloadsDir = path.join(workDir, "payloads");
  mkdirSync(payloadsDir, { recursive: true });
  const versions = {};
  for (const tag of ["v1", "v2", "v3"]) {
    const cli = path.join(payloadsDir, `fuyu-${tag}.exe`);
    const marker = path.join(payloadsDir, `marker-${tag}.txt`);
    const hash = makePayloadExe(cli, tag.toUpperCase());
    writeFileSync(marker, `${tag}\n`);
    const { compiled, outFile } = compileInstallerScript(makensis, macros, workDir, `setup-${tag}`, { cliSrc: cli, markerSrc: marker });
    assert.equal(compiled.status, 0, `makensis failed (${compiled.status}): ${compiled.stdout}\n${compiled.stderr}`);
    assert.ok(existsSync(outFile), `Expected compiled installer at ${outFile}`);
    versions[tag] = { hash, setup: outFile };
  }
  return versions;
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

async function startExclusiveLock(filePath) {
  const psScript = [
    "$fs = [System.IO.File]::Open($env:FUYU_LOCK_PATH, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::Read)",
    '[Console]::Out.WriteLine("LOCKED"); [Console]::Out.Flush(); Start-Sleep -Seconds 60; $fs.Close()',
  ].join("; ");
  const child = spawn("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", psScript], {
    env: { ...process.env, FUYU_LOCK_PATH: filePath },
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: true,
  });
  let stdout = "";
  let stderr = "";
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`Timed out waiting for exclusive lock: ${stderr}`)), 10000);
    child.stdout.on("data", (chunk) => {
      stdout += chunk.toString("utf8");
      if (stdout.includes("LOCKED")) {
        clearTimeout(timer);
        resolve();
      }
    });
    child.stderr.on("data", (chunk) => {
      stderr += chunk.toString("utf8");
    });
    child.on("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`Lock holder exited early (${code}): ${stderr}`));
    });
  });
  return child;
}

async function stopProcess(child) {
  if (!child || child.exitCode !== null) return;
  const exited = new Promise((resolve) => child.once("exit", resolve));
  try {
    child.kill("SIGKILL");
  } catch {
    return;
  }
  await Promise.race([exited, new Promise((resolve) => setTimeout(resolve, 5000))]);
}

function listOldFiles(binDir) {
  if (!existsSync(binDir)) return [];
  return readdirSync(binDir).filter((name) => name.toLowerCase().endsWith(".old")).sort();
}

function readPendingFileRenames(needle) {
  const query = spawnSync(
    "reg.exe",
    ["query", "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager", "/v", "PendingFileRenameOperations"],
    { encoding: "utf8", windowsHide: true },
  );
  if (query.status !== 0) return [];
  const match = query.stdout.match(/PendingFileRenameOperations\s+REG_MULTI_SZ\s+(.*)/);
  if (!match) return [];
  const lower = needle.toLowerCase();
  return match[1].trim().split("\\0").filter((entry) => entry && entry.toLowerCase().includes(lower));
}

test("passive and silent installs skip bin\\fuyu.exe and finish cleanly when rename also fails", async (t) => {
  const makensis = requireMakensis(t);
  if (!makensis) return;

  const macros = extractBusyFileMacros();
  const workDir = mkdtempSync(path.join(os.tmpdir(), "fuyu-nsis-busy-"));
  const spawned = [];

  try {
    const { v1, v2, v3 } = prepareVersions(makensis, macros, workDir);
    const installDir = path.join(workDir, "unrenameable");
    const binExe = path.join(installDir, "bin", "fuyu.exe");
    const markerDest = path.join(installDir, "plugins-v3", "marker.txt");
    const instSuccess = path.join(installDir, "inst-success.txt");

    assert.equal(runInstaller(v1.setup, ["/S", `/D=${installDir}`]).status, 0);
    const locker = await startExclusiveLock(binExe);
    spawned.push(locker);

    rmSync(instSuccess, { force: true });
    assert.equal(runInstaller(v2.setup, ["/P", "/UPDATE", `/D=${installDir}`]).status, 0, "passive /P /UPDATE must finish with exit 0 when rename fails");
    assert.equal(sha256(binExe), v1.hash, "existing bin\\fuyu.exe should stay intact when skipped");
    assert.equal(readFileSync(markerDest, "utf8"), "v2\n", "remaining resources must still be installed");
    assert.ok(existsSync(instSuccess), ".onInstSuccess must still run to relaunch Fuyu");
    assert.ok(existsSync(path.join(installDir, "uninstall.exe")), "WriteUninstaller must still run");

    rmSync(instSuccess, { force: true });
    assert.equal(runInstaller(v3.setup, ["/S", `/D=${installDir}`]).status, 0, "silent /S must finish with exit 0 when rename fails");
    assert.equal(sha256(binExe), v1.hash);
    assert.equal(readFileSync(markerDest, "utf8"), "v3\n");
    assert.ok(existsSync(instSuccess));

    assert.equal(runInstaller(path.join(installDir, "uninstall.exe"), ["/S", `_?=${installDir}`]).status, 0, "uninstall must exit 0 when rename fails");
    assert.ok(!existsSync(markerDest), "other resources should still be removed on uninstall");
    assert.ok(existsSync(binExe), "unrenameable bin\\fuyu.exe remains until lock releases");

    await stopProcess(locker);
    assert.equal(runInstaller(v2.setup, ["/S", `/D=${installDir}`]).status, 0);
    assert.equal(sha256(binExe), v2.hash, "bin\\fuyu.exe should update normally once exclusive lock is gone");
    assert.deepEqual(readPendingFileRenames(path.basename(workDir)), [], "must not write PendingFileRenameOperations");
  } finally {
    for (const child of spawned) await stopProcess(child);
    rmSync(workDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test("compile-time guard rejects unhandled .exe resources while allowing CLI-less dev builds", (t) => {
  const makensis = requireMakensis(t);
  if (!makensis) return;

  const macros = extractBusyFileMacros();
  const workDir = mkdtempSync(path.join(os.tmpdir(), "fuyu-nsis-busy-"));

  try {
    const cliSrc = path.join(workDir, "fuyu.exe");
    const markerSrc = path.join(workDir, "marker.txt");
    makePayloadExe(cliSrc, "GUARD");
    writeFileSync(markerSrc, "ok\n");

    const badInstall = compileInstallerScript(makensis, macros, workDir, "bad-install", { cliTarget: ".\\bin\\fuyu.exe", cliSrc, markerSrc, uninstallCliTarget: null });
    assert.notEqual(badInstall.compiled.status, 0, "InstallResource must reject mismatched .exe resource path at compile time");

    const badUninstall = compileInstallerScript(makensis, macros, workDir, "bad-uninstall", { cliTarget: null, cliSrc: null, markerSrc, uninstallCliTarget: "cli\\fuyu.exe" });
    assert.notEqual(badUninstall.compiled.status, 0, "UninstallResource must reject mismatched .exe resource path at compile time");

    const devNoCli = compileInstallerScript(makensis, macros, workDir, "dev-no-cli", { cliTarget: null, cliSrc: null, markerSrc, uninstallCliTarget: null });
    assert.equal(devNoCli.compiled.status, 0, `CLI-less dev build must still compile: ${devNoCli.compiled.stdout}\n${devNoCli.compiled.stderr}`);

    const slashCli = compileInstallerScript(makensis, macros, workDir, "slash-cli", { cliTarget: "bin/fuyu.exe", cliSrc, markerSrc });
    assert.equal(slashCli.compiled.status, 0, `forward-slash bin/fuyu.exe must compile: ${slashCli.compiled.stdout}\n${slashCli.compiled.stderr}`);
  } finally {
    rmSync(workDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test("real NSIS installer replaces locked bin\\fuyu.exe across passive, silent, multi-lock and uninstall flows", async (t) => {
  const makensis = requireMakensis(t);
  if (!makensis) return;

  const macros = extractBusyFileMacros();
  const workDir = mkdtempSync(path.join(os.tmpdir(), "fuyu-nsis-busy-"));
  const spawned = [];

  try {
    const { v1, v2, v3 } = prepareVersions(makensis, macros, workDir);
    const installDir = path.join(workDir, "install-root");
    const binDir = path.join(installDir, "bin");
    const binExe = path.join(binDir, "fuyu.exe");
    const markerDest = path.join(installDir, "plugins-v3", "marker.txt");

    assert.equal(runInstaller(v1.setup, ["/S", `/D=${installDir}`]).status, 0);
    assert.equal(sha256(binExe), v1.hash);
    assert.equal(readFileSync(markerDest, "utf8"), "v1\n");
    assert.deepEqual(listOldFiles(binDir), []);

    assert.equal(runInstaller(v2.setup, ["/S", `/D=${installDir}`]).status, 0);
    assert.equal(sha256(binExe), v2.hash);
    assert.equal(readFileSync(markerDest, "utf8"), "v2\n");
    assert.deepEqual(listOldFiles(binDir), []);

    assert.equal(runInstaller(v1.setup, ["/S", `/D=${installDir}`]).status, 0);
    const procV1 = await startBusyProcess(binExe);
    spawned.push(procV1);

    assert.equal(runInstaller(v2.setup, ["/P", "/UPDATE", `/D=${installDir}`]).status, 0, "passive /P /UPDATE should succeed while bin\\fuyu.exe is locked");
    assert.equal(sha256(binExe), v2.hash);
    assert.equal(readFileSync(markerDest, "utf8"), "v2\n");
    assert.ok(!existsSync(path.join(installDir, "reboot-flag.txt")), "rotating locked bin\\fuyu.exe must not trigger NSIS reboot prompt");
    assert.ok(isAlive(procV1.pid), "existing locked process must not be killed");
    assert.deepEqual(listOldFiles(binDir), ["fuyu.exe.old"]);
    assert.equal(sha256(path.join(binDir, "fuyu.exe.old")), v1.hash);

    const procV2 = await startBusyProcess(binExe);
    spawned.push(procV2);

    assert.equal(runInstaller(v3.setup, ["/S", `/D=${installDir}`]).status, 0);
    assert.equal(sha256(binExe), v3.hash);
    assert.ok(isAlive(procV1.pid) && isAlive(procV2.pid));
    assert.deepEqual(listOldFiles(binDir), ["fuyu.exe.1.old", "fuyu.exe.old"]);
    assert.equal(sha256(path.join(binDir, "fuyu.exe.1.old")), v2.hash);

    await stopProcess(procV1);
    await stopProcess(procV2);

    assert.equal(runInstaller(v3.setup, ["/S", `/D=${installDir}`]).status, 0);
    assert.equal(sha256(binExe), v3.hash);
    assert.deepEqual(listOldFiles(binDir), [], "all unlocked .old leftovers should be cleaned on next install");

    const procV3 = await startBusyProcess(binExe);
    spawned.push(procV3);

    assert.equal(runInstaller(path.join(installDir, "uninstall.exe"), ["/S", `_?=${installDir}`]).status, 0, "uninstall should succeed while bin\\fuyu.exe is locked");
    assert.ok(!existsSync(binExe), "bin\\fuyu.exe should be moved aside during uninstall");
    assert.ok(!existsSync(markerDest), "other resources should be removed during uninstall");
    assert.ok(isAlive(procV3.pid), "locked process should remain alive during uninstall");
    assert.deepEqual(listOldFiles(binDir), ["fuyu.exe.old"]);

    await stopProcess(procV3);

    const reinstallDir = path.join(workDir, "reinstall-flow");
    const reinstallBin = path.join(reinstallDir, "bin", "fuyu.exe");
    assert.equal(runInstaller(v1.setup, ["/S", `/D=${reinstallDir}`]).status, 0);
    const procReinstall = await startBusyProcess(reinstallBin);
    spawned.push(procReinstall);
    assert.equal(runInstaller(path.join(reinstallDir, "uninstall.exe"), ["/REINSTALL", "/S", `_?=${reinstallDir}`]).status, 0);
    assert.equal(runInstaller(v2.setup, ["/S", `/D=${reinstallDir}`]).status, 0);
    assert.equal(sha256(reinstallBin), v2.hash);
    assert.ok(isAlive(procReinstall.pid));
    assert.deepEqual(listOldFiles(path.join(reinstallDir, "bin")), ["fuyu.exe.old"]);
    await stopProcess(procReinstall);

    const cleanDir = path.join(workDir, "clean-uninstall");
    assert.equal(runInstaller(v1.setup, ["/S", `/D=${cleanDir}`]).status, 0);
    writeFileSync(path.join(cleanDir, "bin", "fuyu.exe.old"), "stale");
    assert.equal(runInstaller(path.join(cleanDir, "uninstall.exe"), ["/S", `_?=${cleanDir}`]).status, 0);
    assert.ok(!existsSync(path.join(cleanDir, "bin")), "unlocked bin\\ and leftover .old should be completely removed on uninstall");

    assert.deepEqual(readPendingFileRenames(path.basename(workDir)), [], "NSIS busy-file flows must not write PendingFileRenameOperations");
  } finally {
    for (const child of spawned) await stopProcess(child);
    rmSync(workDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
