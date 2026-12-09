import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { safetyGate, sensitivePathReason } from "../../../scripts/gate/safety.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const HOOKS_JSON = path.join(ROOT, ".agents", "hooks.json");

const agyShell = (command, cwd = ROOT) => ({
  hookEventName: "PreToolUse",
  cwd,
  toolCall: { id: "tc-1", name: "run_command", args: { CommandLine: command } },
});

const agyFile = (name, filePath, cwd = ROOT) => ({
  hookEventName: "PreToolUse",
  cwd,
  toolCall: { id: "tc-2", name, args: { Path: filePath } },
});

const claudeShell = (command, tool = "Bash", cwd = ROOT) => ({
  tool_name: tool,
  cwd,
  tool_input: { command },
});

const claudeFile = (filePath, tool = "Read", cwd = ROOT) => ({
  tool_name: tool,
  cwd,
  tool_input: { file_path: filePath },
});

function runHookProcess(scriptRelPath, payload, env = {}) {
  return spawnSync(process.execPath, [path.join(ROOT, scriptRelPath)], {
    cwd: ROOT,
    input: JSON.stringify(payload),
    encoding: "utf8",
    env: { ...process.env, ...env },
  });
}

test(".agents/hooks.json registers safety, rules, and heavy gates under PreToolUse", () => {
  const config = JSON.parse(readFileSync(HOOKS_JSON, "utf8"));
  const commands = Object.values(config)
    .flatMap((entry) => entry.PreToolUse ?? [])
    .flatMap((group) => group.hooks ?? [])
    .map((hook) => hook.command);
  const hookDir = path.dirname(HOOKS_JSON);
  const scripts = commands.map((command) => path.resolve(hookDir, command.replace(/^node\s+/, "")));
  for (const wanted of ["scripts/gate/safety.mjs", "scripts/gate/gate.mjs", "scripts/heavy/gate.mjs"]) {
    assert.ok(scripts.includes(path.join(ROOT, wanted)), `${wanted} is registered relative to .agents/`);
  }
  for (const script of scripts) assert.ok(existsSync(script), `${script} exists when run from .agents/`);
});

test("blocks destructive git commands identically across POSIX and Windows PowerShell", () => {
  const blocked = [
    "git stash",
    "git stash push -m wip",
    "git -C /repo reset --hard HEAD~1",
    "git rebase origin/main",
    "git checkout -- src/App.tsx",
    "git checkout HEAD -- src/App.tsx",
    "git clean -fd",
    "git push --force origin main",
    "git push -f",
    "git push -uf origin feat",
    "git branch -D feat/old",
    "git branch --delete --force feat/old",
    "sudo git reset --hard",
    "env FOO=1 git stash",
    'bash -c "git reset --hard"',
    'pwsh -Command "git push --force"',
    "& git reset --hard",
  ];
  for (const command of blocked) {
    assert.ok(safetyGate(agyShell(command), { platform: "darwin" }), `darwin agy should deny: ${command}`);
    assert.ok(safetyGate(agyShell(command), { platform: "win32" }), `win32 agy should deny: ${command}`);
    assert.ok(safetyGate(claudeShell(command, "Bash"), { platform: "darwin" }), `bash should deny: ${command}`);
    assert.ok(safetyGate(claudeShell(command, "PowerShell"), { platform: "win32" }), `pwsh should deny: ${command}`);
  }
});

test("allows safe git operations including --force-with-lease, unstage, and branch switches", () => {
  const allowed = [
    "git status --short",
    "git reset -q -- src/App.tsx",
    "git reset --soft HEAD~1",
    "git checkout main",
    "git checkout -b feat/new-work",
    "git push --force-with-lease=refs/heads/land/a:123 origin HEAD:refs/heads/land/a",
    "git branch -d feat/merged",
    'git commit -m "fix: mention git reset --hard and git stash in message" -- docs/a.md',
  ];
  for (const command of allowed) {
    assert.equal(safetyGate(agyShell(command), { platform: "darwin" }), null, `darwin should allow: ${command}`);
    assert.equal(safetyGate(agyShell(command), { platform: "win32" }), null, `win32 should allow: ${command}`);
  }
});

test("blocks gh pr merge --admin while allowing normal merge commands", () => {
  for (const command of [
    "gh pr merge 1632 --admin",
    "gh pr merge --repo TixXin/fuyu 1632 --merge --admin",
    "gh --repo TixXin/fuyu pr merge 1632 --admin",
  ]) {
    assert.match(safetyGate(agyShell(command), { platform: "darwin" }) ?? "", /--admin/);
    assert.match(safetyGate(agyShell(command), { platform: "win32" }) ?? "", /--admin/);
  }
  for (const command of [
    "gh pr merge 1632 --auto --merge",
    "gh pr merge 1632 --disable-auto",
    "gh pr view 1632 --json state",
  ]) {
    assert.equal(safetyGate(agyShell(command), { platform: "darwin" }), null);
    assert.equal(safetyGate(agyShell(command), { platform: "win32" }), null);
  }
});

test("blocks killing Fuyu or Orca processes on Mac and Windows without blocking unrelated kills", () => {
  for (const command of [
    "pkill -f fuyu",
    "pkill -9 Fuyu",
    "killall Orca",
    "taskkill /IM fuyu.exe /F",
    "taskkill /IM Orca.exe /T /F",
    "Stop-Process -Name fuyu -Force",
    "Get-Process fuyu | Stop-Process -Force",
    "pgrep -f fuyu | xargs kill",
  ]) {
    assert.match(safetyGate(agyShell(command), { platform: "darwin" }) ?? "", /浮屿|Orca/);
    assert.match(safetyGate(agyShell(command), { platform: "win32" }) ?? "", /浮屿|Orca/);
  }
  for (const command of [
    "taskkill /PID 12345 /T /F",
    "pkill -f vite",
    "Stop-Process -Id 9999 -Force",
  ]) {
    assert.equal(safetyGate(agyShell(command), { platform: "darwin" }), null);
    assert.equal(safetyGate(agyShell(command), { platform: "win32" }), null);
  }
});

test("blocks pnpm tauri dev while allowing build and normal pnpm scripts", () => {
  for (const command of [
    "pnpm tauri dev",
    "pnpm run tauri dev",
    "pnpm -C . tauri dev --no-watch",
    "npx tauri dev",
    "cargo tauri dev",
    "nohup pnpm tauri dev",
  ]) {
    assert.match(safetyGate(agyShell(command), { platform: "darwin" }) ?? "", /tauri dev/);
    assert.match(safetyGate(agyShell(command), { platform: "win32" }) ?? "", /tauri dev/);
  }
  for (const command of ["pnpm build:exe", "pnpm check:tasks", "pnpm test:changed"]) {
    assert.equal(safetyGate(agyShell(command), { platform: "darwin" }), null);
    assert.equal(safetyGate(agyShell(command), { platform: "win32" }), null);
  }
});

test("blocks reading or writing ~/.tauri, ~/.ssh, .env, and Fuyu user data dirs across tools and shells", () => {
  const macOpts = { platform: "darwin", home: "/Users/alice", env: {} };
  const winOpts = {
    platform: "win32",
    home: "C:\\Users\\alice",
    env: { APPDATA: "C:\\Users\\alice\\AppData\\Roaming", LOCALAPPDATA: "C:\\Users\\alice\\AppData\\Local" },
  };
  const sensitivePaths = [
    ["~/.tauri/fuyu/updater.key", macOpts],
    ["/Users/alice/.tauri/fuyu/updater.key", macOpts],
    ["C:\\Users\\alice\\.tauri\\fuyu\\updater.key", winOpts],
    ["/c/Users/alice/.tauri/fuyu/updater.key", winOpts],
    ["~/.ssh/id_ed25519", macOpts],
    ["C:\\Users\\alice\\.ssh\\config", winOpts],
    [".env", macOpts],
    ["deploy/.env.production", macOpts],
    ["~/.fuyu/settings.json", macOpts],
    ["/Users/alice/Library/Application Support/com.tixxin.fuyu/home.json", macOpts],
    ["/Users/alice/Library/WebKit/com.tixxin.fuyu/data", macOpts],
    ["C:\\Users\\alice\\AppData\\Roaming\\com.tixxin.fuyu\\home.json", winOpts],
    ["C:\\Users\\alice\\AppData\\Local\\Fuyu\\fuyu.exe", winOpts],
    ["C:\\Users\\alice\\AppData\\Local\\com.tixxin.fuyu\\EBWebView", winOpts],
  ];
  for (const [target, opts] of sensitivePaths) {
    assert.ok(sensitivePathReason(target, opts), `should block path: ${target}`);
    assert.ok(safetyGate(agyFile("read_file", target), opts), `read_file should block: ${target}`);
    assert.ok(safetyGate(agyFile("write_file", target), opts), `write_file should block: ${target}`);
    assert.ok(safetyGate(agyFile("edit_file", target), opts), `edit_file should block: ${target}`);
    assert.ok(safetyGate(claudeFile(target, "Read"), opts), `Claude Read should block: ${target}`);
  }
  for (const safe of [".env.example", "deploy/.env.sample", ".env.template", "src/App.tsx", "docs/architecture/data-storage.md"]) {
    assert.equal(sensitivePathReason(safe, macOpts), null, `should allow: ${safe}`);
    assert.equal(safetyGate(agyFile("read_file", safe), macOpts), null, `read_file should allow: ${safe}`);
  }
  const blockedShells = [
    ["cat ~/.tauri/fuyu/updater.key", macOpts],
    ["cp ~/.ssh/id_rsa /tmp/out", macOpts],
    ["cat .env", macOpts],
    ['echo "SECRET=1" > .env', macOpts],
    ["Get-Content $env:USERPROFILE\\.tauri\\fuyu\\updater.key", winOpts],
    ["Get-Content $env:APPDATA\\com.tixxin.fuyu\\home.json", winOpts],
    ["type %LOCALAPPDATA%\\Fuyu\\fuyu.exe", winOpts],
    ["python3 -c \"print(open('.env').read())\"", macOpts],
  ];
  for (const [command, opts] of blockedShells) {
    assert.ok(safetyGate(agyShell(command), opts), `shell should block: ${command}`);
  }
  assert.equal(safetyGate(agyShell("cat deploy/.env.example"), macOpts), null);
  assert.equal(safetyGate(agyShell('git commit -m "protect ~/.tauri and .env" -- docs/a.md'), macOpts), null);
});

test("CLI protocol outputs JSON decision with exit 0 for Antigravity and exit 2 on stderr for Claude Code", () => {
  const deniedAgy = runHookProcess("scripts/gate/safety.mjs", agyShell("git reset --hard"));
  assert.equal(deniedAgy.status, 0);
  const deniedJson = JSON.parse(deniedAgy.stdout);
  assert.equal(deniedJson.decision, "deny");
  assert.match(deniedJson.reason, /git reset --hard/);

  const allowedAgy = runHookProcess("scripts/gate/safety.mjs", agyShell("git status"));
  assert.equal(allowedAgy.status, 0);
  assert.deepEqual(JSON.parse(allowedAgy.stdout), { decision: "allow" });

  const deniedClaude = runHookProcess("scripts/gate/safety.mjs", claudeShell("git reset --hard"));
  assert.equal(deniedClaude.status, 2);
  assert.match(deniedClaude.stderr, /git reset --hard/);

  const allowedClaude = runHookProcess("scripts/gate/safety.mjs", claudeShell("git status"));
  assert.equal(allowedClaude.status, 0);
  assert.equal(allowedClaude.stdout, "");

  const heavyDeniedAgy = runHookProcess("scripts/heavy/gate.mjs", agyShell("cargo test"), {
    FUYU_HEAVY_REMOTE: "off",
    FUYU_HEAVY_LOCAL_TESTS: "1",
  });
  assert.equal(heavyDeniedAgy.status, 0);
  assert.equal(JSON.parse(heavyDeniedAgy.stdout).decision, "deny");
});
