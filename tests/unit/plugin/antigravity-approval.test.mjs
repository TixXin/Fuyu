import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { hookCommand, hooksFile, install, installed, layoutOf, uninstall, PLUGIN_DIR_NAME } from "../../../plugins/v3/official/antigravity-approval/src/install.ts";
import { normalizeConfig, remember, DEFAULT_CONFIG } from "../../../plugins/v3/official/antigravity-approval/src/model.ts";
import { cliDecidesAlone, isCliSession, isReadOnly, parseCliRules, parseToolCall, replyFor, toolInputFor } from "../../../plugins/v3/official/antigravity-approval/src/policy.ts";

const cleanup = [];
after(() => {
  for (const step of cleanup.reverse()) step();
});

test("read-only commands pass quietly and anything that writes or chains a writer is asked", () => {
  for (const command of ["ls -la", "git status --short", "git diff HEAD~1 | head -50", "rg foo src && cat README.md", "Get-ChildItem C:\\repo", "find . -name '*.ts'"]) {
    assert.equal(isReadOnly(command), true, command);
  }
  for (const command of ["", "rm -rf build", "git push", "git status && npm install", "echo hi > out.txt", "cat $(which node)", "find . -delete", "sed -i s/a/b/ f", "pnpm test"]) {
    assert.equal(isReadOnly(command), false, command);
  }
});

test("the agy CLI decides alone on always-proceed and on its own allow or deny rules", () => {
  const rules = parseCliRules({ toolPermission: "ask", permissions: { allow: ["command(git)", "command(pnpm)", "nonsense"], deny: ["command(git push --force)"] } });
  assert.deepEqual(rules, { alwaysProceed: false, allow: ["git", "pnpm"], deny: ["git push --force"] });
  assert.equal(cliDecidesAlone("git commit -m x && pnpm test", rules), true);
  assert.equal(cliDecidesAlone("git push --force origin main", rules), true);
  assert.equal(cliDecidesAlone("rm -rf build", rules), false);
  assert.equal(cliDecidesAlone("gitk", rules), false);
  assert.equal(cliDecidesAlone("rm -rf build", parseCliRules({ toolPermission: "always-proceed" })), true);
  assert.deepEqual(parseCliRules("broken"), { alwaysProceed: false, allow: [], deny: [] });
  assert.equal(isCliSession("/Users/a/.gemini/antigravity-cli/brain/c1/transcript.jsonl"), true);
  assert.equal(isCliSession("C:\\Users\\a\\.gemini\\antigravity-ide\\brain\\c1\\t.jsonl"), false);
});

test("hook input becomes a tool call and island answers become Antigravity replies", () => {
  const call = parseToolCall({ conversationId: "c1", workspacePaths: ["C:/repo"], transcriptPath: "/t.jsonl", toolCall: { name: "default_api__run_command", args: { CommandLine: "npm install", Cwd: "/repo/app" } } });
  assert.deepEqual(call, { sessionId: "c1", cwd: "/repo/app", toolName: "run_command", command: "npm install", args: { CommandLine: "npm install", Cwd: "/repo/app" }, transcriptPath: "/t.jsonl" });
  assert.deepEqual(toolInputFor(call), { command: "npm install", cwd: "/repo/app" });
  assert.equal(parseToolCall({ toolCall: { name: "run_command" } }), null);
  assert.equal(parseToolCall("x"), null);
  assert.deepEqual(replyFor({ decision: "allow" }), { decision: "allow" });
  assert.deepEqual(replyFor({ decision: "deny", message: " 不行 " }), { decision: "deny", reason: "不行" });
  assert.deepEqual(replyFor({ decision: "deny" }), { decision: "deny", reason: "Denied on the Fuyu island" });
  assert.deepEqual(replyFor({ decision: "ask" }), {});
});

test("config and the recent list stay small and keep old values", () => {
  assert.deepEqual(normalizeConfig(null), DEFAULT_CONFIG);
  assert.deepEqual(normalizeConfig({ skipReadOnly: false, enabled: "yes" }), { ...DEFAULT_CONFIG, skipReadOnly: false });
  let recent = [];
  for (let index = 0; index < 9; index += 1) recent = remember(recent, { at: index, command: "x".repeat(300), verdict: "allow" });
  assert.equal(recent.length, 6);
  assert.equal(recent[0].at, 8);
  assert.equal(recent[0].command.length, 200);
});

test("the hook lives in its own Antigravity plugin folder and leaves when uninstalled", () => {
  const home = mkdtempSync(join(tmpdir(), "agy-approval-home-"));
  cleanup.push(() => rmSync(home, { recursive: true, force: true }));
  const layout = layoutOf(home);
  mkdirSync(join(home, ".gemini", "config"), { recursive: true });
  writeFileSync(join(home, ".gemini", "config", "hooks.json"), '{"fuyu":{"enabled":true}}');
  install(layout, { node: "/usr/bin/node", platform: "darwin", version: "0.1.0", port: 4567, key: "k" });
  assert.equal(installed(layout), true);
  const hooks = JSON.parse(readFileSync(join(layout.dir, "hooks.json"), "utf8"));
  assert.equal(hooks[PLUGIN_DIR_NAME].PreToolUse[0].matcher, "run_command");
  assert.equal(hooks[PLUGIN_DIR_NAME].PreToolUse[0].hooks[0].timeout, 130);
  assert.equal(JSON.parse(readFileSync(join(layout.dir, "plugin.json"), "utf8")).managedBy, "fuyu");
  assert.deepEqual(JSON.parse(readFileSync(layout.target, "utf8")), { port: 4567, key: "k" });
  uninstall(layout);
  assert.equal(existsSync(layout.dir), false);
  assert.equal(readFileSync(join(home, ".gemini", "config", "hooks.json"), "utf8"), '{"fuyu":{"enabled":true}}');
});

test("hook commands fall back to an empty answer when the relay or node is gone", () => {
  assert.equal(hookCommand("/n/node", "/h/it's/relay.mjs", "darwin"), "[ -f '/h/it'\\''s/relay.mjs' ] && [ -x '/n/node' ] && exec '/n/node' '/h/it'\\''s/relay.mjs' || printf '{}'");
  assert.equal(hookCommand("C:\\n\\node.exe", "C:\\h\\relay.mjs", "win32"), 'cmd.exe /d /s /c "if exist "C:\\h\\relay.mjs" ("C:\\n\\node.exe" "C:\\h\\relay.mjs") else echo {}"');
  assert.deepEqual(Object.keys(hooksFile("x")), [PLUGIN_DIR_NAME]);
});

function runRelay(relay, input) {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [relay], { stdio: ["pipe", "pipe", "inherit"] });
    let out = "";
    child.stdout.on("data", (chunk) => (out += chunk));
    child.on("close", () => resolve(out));
    child.stdin.end(input);
  });
}

test("the relay forwards the hook input with its key and fails open on any trouble", async () => {
  const home = mkdtempSync(join(tmpdir(), "agy-approval-relay-"));
  cleanup.push(() => rmSync(home, { recursive: true, force: true }));
  const layout = layoutOf(home);
  const seen = [];
  const server = createServer((req, res) => {
    let body = "";
    req.on("data", (chunk) => (body += chunk));
    req.on("end", () => {
      seen.push({ url: req.url, key: req.headers["x-fuyu-key"], body });
      res.end(body.includes("broken") ? "not json" : '{"decision":"allow"}');
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  cleanup.push(() => server.close());
  install(layout, { node: process.execPath, platform: process.platform, version: "0.1.0", port: server.address().port, key: "secret-key" });

  assert.equal(await runRelay(layout.relay, '{"conversationId":"c1"}'), '{"decision":"allow"}');
  assert.deepEqual(seen[0], { url: "/pre-tool-use", key: "secret-key", body: '{"conversationId":"c1"}' });
  assert.equal(await runRelay(layout.relay, '{"broken":true}'), "{}");

  writeFileSync(layout.target, JSON.stringify({ port: 1, key: "secret-key" }));
  assert.equal(await runRelay(layout.relay, "{}"), "{}");
  rmSync(layout.target);
  assert.equal(await runRelay(layout.relay, "{}"), "{}");
});
