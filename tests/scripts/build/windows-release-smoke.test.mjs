import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const SCRIPT = path.join(ROOT, "scripts/ci/windows-release-smoke.ps1");
const CI_YML = path.join(ROOT, ".github/workflows/ci.yml");
const RELEASE_WIN_YML = path.join(ROOT, ".github/workflows/release-windows.yml");
const RELEASE_SMOKE_YML = path.join(ROOT, ".github/workflows/release-smoke.yml");
const SMOKE_PS1 = path.join(ROOT, "scripts/release/smoke-test.ps1");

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

test("regular PR ci.yml does not build release fuyu.exe or run windows-release-smoke.ps1", () => {
  const yml = readFileSync(CI_YML, "utf8").replace(/\r\n/g, "\n");
  const rustStart = yml.indexOf("\n  rust:\n");
  const macStart = yml.indexOf("\n  rust-macos:\n");
  assert.ok(rustStart !== -1 && macStart > rustStart);
  const rustJob = yml.slice(rustStart, macStart);
  assert.doesNotMatch(rustJob, /cargo build --manifest-path src\/desktop\/tauri\/Cargo\.toml --release --bin fuyu/);
  assert.doesNotMatch(rustJob, /windows-release-smoke\.ps1/);
  assert.match(yml, /needs:\s*\[scope,\s*docs,\s*frontend,\s*regression,\s*rust,\s*rust-macos,\s*mobile,\s*next,\s*next-app,\s*next-app-macos,\s*next-page\]/);
});

test("release-windows.yml runs windows-release-smoke.ps1 after collect and before upload-artifact", () => {
  const yml = readFileSync(RELEASE_WIN_YML, "utf8").replace(/\r\n/g, "\n");
  const collectAt = yml.indexOf('node scripts/release/windows-build.mjs collect "$env:VERSION"');
  const smokeAt = yml.indexOf("./scripts/ci/windows-release-smoke.ps1 -Exe out/fuyu.exe");
  const uploadAt = yml.indexOf("uses: actions/upload-artifact@");
  assert.ok(collectAt !== -1, "expected collect step in release-windows.yml");
  assert.ok(smokeAt > collectAt, "expected windows-release-smoke.ps1 after collect");
  assert.ok(uploadAt > smokeAt, "expected upload-artifact after windows-release-smoke.ps1");
});

test("release-smoke.yml and smoke-test.ps1 run manifest check, plugin host ready, v2 upgrade, and graceful exit", () => {
  const yml = readFileSync(RELEASE_SMOKE_YML, "utf8").replace(/\r\n/g, "\n");
  assert.match(yml, /scripts\/ci\/windows-release-smoke\.ps1/);
  assert.match(yml, /scripts\/release\/v2-upgrade-smoke\.mjs/);
  assert.match(yml, /scripts\/release\/smoke-test\.ps1/);

  const ps1 = readFileSync(SMOKE_PS1, "utf8").replace(/\r\n/g, "\n");
  assert.match(ps1, /scripts\/ci\/windows-release-smoke\.ps1 -Exe \$exe -ManifestOnly/);
  assert.match(ps1, /scripts\/release\/v2-upgrade-smoke\.mjs --seed/);
  assert.match(ps1, /scripts\/release\/v2-upgrade-smoke\.mjs --verify/);
  assert.match(ps1, /RequestClose\(/);
  assert.match(ps1, /WM_CLOSE/);
  assert.match(ps1, /Graceful exit OK/);
});

test("windows-release-smoke.ps1 validates embedded Common-Controls 6.0 manifests on Windows", { skip: process.platform !== "win32" }, () => {
  const shell = pickShell();
  assert.ok(shell, "expected pwsh or powershell.exe on Windows");

  const missing = runSmoke(shell, ["-Exe", path.join(ROOT, "src/desktop/tauri/target/release/does-not-exist.exe"), "-ManifestOnly"]);
  assert.notEqual(missing.status, 0);
  assert.match(`${missing.stdout}\n${missing.stderr}`, /Executable not found/);

  const whoami = path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "whoami.exe");
  if (existsSync(whoami)) {
    const failed = runSmoke(shell, ["-Exe", whoami, "-ManifestOnly"]);
    assert.notEqual(failed.status, 0);
    assert.match(`${failed.stdout}\n${failed.stderr}`, /Common-Controls 6\.0|RT_MANIFEST/);
  }

  const positiveCandidates = [
    path.join(ROOT, "src/desktop/tauri/target/release/fuyu.exe"),
    path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "taskmgr.exe"),
    path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "notepad.exe"),
  ];
  const positive = positiveCandidates.find((file) => existsSync(file));
  assert.ok(positive, "expected at least one Windows binary with Common-Controls 6.0 manifest");
  const passed = runSmoke(shell, ["-Exe", positive, "-ManifestOnly"]);
  assert.equal(passed.status, 0, `${passed.stdout}\n${passed.stderr}`);
  assert.match(passed.stdout, /Manifest OK:.*Microsoft\.Windows\.Common-Controls 6\.0/);
});
