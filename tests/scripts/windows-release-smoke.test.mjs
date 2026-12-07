import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const SCRIPT = path.join(ROOT, "scripts/ci/windows-release-smoke.ps1");

function pickShell() {
  for (const candidate of ["pwsh", "powershell.exe"]) {
    const probe = spawnSync(candidate, ["-NoProfile", "-Command", "$PSVersionTable.PSVersion.Major"], { encoding: "utf8" });
    if (probe.status === 0) return candidate;
  }
  return null;
}

function runSmoke(shell, args) {
  return spawnSync(shell, ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", SCRIPT, ...args], {
    cwd: ROOT,
    encoding: "utf8",
  });
}

test("windows-release-smoke.ps1 validates embedded Common-Controls 6.0 manifests on Windows", { skip: process.platform !== "win32" }, () => {
  const shell = pickShell();
  assert.ok(shell, "expected pwsh or powershell.exe on Windows");

  const missing = runSmoke(shell, ["-Exe", path.join(ROOT, "src-tauri/target/release/does-not-exist.exe"), "-ManifestOnly"]);
  assert.notEqual(missing.status, 0);
  assert.match(`${missing.stdout}\n${missing.stderr}`, /Executable not found/);

  const whoami = path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "whoami.exe");
  if (existsSync(whoami)) {
    const failed = runSmoke(shell, ["-Exe", whoami, "-ManifestOnly"]);
    assert.notEqual(failed.status, 0);
    assert.match(`${failed.stdout}\n${failed.stderr}`, /Common-Controls 6\.0|RT_MANIFEST/);
  }

  const positiveCandidates = [
    path.join(ROOT, "src-tauri/target/release/fuyu.exe"),
    path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "taskmgr.exe"),
    path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "notepad.exe"),
  ];
  const positive = positiveCandidates.find((file) => existsSync(file));
  assert.ok(positive, "expected at least one Windows binary with Common-Controls 6.0 manifest");
  const passed = runSmoke(shell, ["-Exe", positive, "-ManifestOnly"]);
  assert.equal(passed.status, 0, `${passed.stdout}\n${passed.stderr}`);
  assert.match(passed.stdout, /Manifest OK:.*Microsoft\.Windows\.Common-Controls 6\.0/);
});
