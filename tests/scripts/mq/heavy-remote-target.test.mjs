import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const HELPER = fileURLToPath(new URL("../../../scripts/heavy/remote-target.ps1", import.meta.url));
const PWSH = spawnSync("pwsh", ["-NoProfile", "-NonInteractive", "-Command", "exit 0"]).status === 0;
const skip = PWSH ? false : "needs PowerShell 7 (pwsh), which the remote Windows runner and Windows CI have";

function runHelper(script, env = {}) {
  const result = spawnSync("pwsh", ["-NoProfile", "-NonInteractive", "-Command", script], {
    encoding: "utf8",
    env: { ...process.env, ...env },
  });
  assert.equal(result.status, 0, result.stderr || result.stdout);
  return result.stdout.trim();
}

test("each remote worktree gets its own real target directory and unlinks any legacy junction without deleting shared cache files (F69)", { skip }, () => {
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-remote-target-"));
  const shared = path.join(dir, "repo", "src", "desktop", "tauri", "target");
  const wt1 = path.join(dir, "wt", "1");
  const wt2 = path.join(dir, "wt", "2");
  try {
    mkdirSync(path.join(shared, "agents"), { recursive: true });
    const sentinel = path.join(shared, "agents", "keep.txt");
    writeFileSync(sentinel, "shared-by-old-runner", "utf8");
    mkdirSync(path.join(wt1, "src", "desktop", "tauri"), { recursive: true });
    mkdirSync(path.join(wt2, "src", "desktop", "tauri"), { recursive: true });

    const out = runHelper(`
      $ErrorActionPreference = "Stop"
      . "${HELPER}"
      $t1 = Join-Path "${wt1}" "src\\desktop\\tauri\\target"
      $t2 = Join-Path "${wt2}" "src\\desktop\\tauri\\target"
      if ($IsWindows) {
        New-Item -ItemType Junction -Path $t1 -Target "${shared}" | Out-Null
        New-Item -ItemType Junction -Path $t2 -Target "${shared}" | Out-Null
      } else {
        New-Item -ItemType SymbolicLink -Path $t1 -Target "${shared}" | Out-Null
        New-Item -ItemType SymbolicLink -Path $t2 -Target "${shared}" | Out-Null
      }
      $r1 = Initialize-CheckoutTarget "${wt1}"
      $r2 = Initialize-CheckoutTarget "${wt2}"
      Write-Output "$r1|$r2"
    `);

    const [r1, r2] = out.split("|");
    assert.equal(path.resolve(r1), path.resolve(wt1, "src", "desktop", "tauri", "target"));
    assert.equal(path.resolve(r2), path.resolve(wt2, "src", "desktop", "tauri", "target"));
    assert.equal(lstatSync(r1).isSymbolicLink(), false, "wt/1 target must be a real directory, not a link");
    assert.equal(lstatSync(r2).isSymbolicLink(), false, "wt/2 target must be a real directory, not a link");
    assert.equal(existsSync(sentinel), true, "unlinking the legacy junction must never delete files inside repo/src/desktop/tauri/target");
    assert.equal(readFileSync(sentinel, "utf8"), "shared-by-old-runner");

    const marker1 = path.join(r1, "agents", "wt1-only.rlib");
    mkdirSync(path.dirname(marker1), { recursive: true });
    writeFileSync(marker1, "from-wt1", "utf8");
    assert.equal(existsSync(path.join(r2, "agents", "wt1-only.rlib")), false, "wt/1 artifacts never leak into wt/2");

    runHelper(`
      $ErrorActionPreference = "Stop"
      . "${HELPER}"
      [void](Initialize-CheckoutTarget "${wt1}")
    `);
    assert.equal(readFileSync(marker1, "utf8"), "from-wt1", "subsequent runs keep the worktree's own warm cache");
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("a dangling legacy junction is replaced with a clean real target directory (F69)", { skip }, () => {
  const dir = mkdtempSync(path.join(tmpdir(), "heavy-remote-target-dangling-"));
  const gone = path.join(dir, "gone-target");
  const wt = path.join(dir, "wt", "3");
  try {
    mkdirSync(gone, { recursive: true });
    mkdirSync(path.join(wt, "src", "desktop", "tauri"), { recursive: true });
    const result = runHelper(`
      $ErrorActionPreference = "Stop"
      . "${HELPER}"
      $t = Join-Path "${wt}" "src\\desktop\\tauri\\target"
      if ($IsWindows) {
        New-Item -ItemType Junction -Path $t -Target "${gone}" | Out-Null
      } else {
        New-Item -ItemType SymbolicLink -Path $t -Target "${gone}" | Out-Null
      }
      Remove-Item -Recurse -Force -Path "${gone}"
      $resolved = Initialize-CheckoutTarget "${wt}"
      $item = Get-Item -LiteralPath $resolved -Force
      $isReparse = [bool]($item.Attributes -band [IO.FileAttributes]::ReparsePoint)
      Write-Output "$resolved|$isReparse"
    `);
    const [resolved, isReparse] = result.split("|");
    assert.equal(path.resolve(resolved), path.resolve(wt, "src", "desktop", "tauri", "target"));
    assert.equal(isReparse, "False");
    assert.equal(existsSync(resolved), true);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
