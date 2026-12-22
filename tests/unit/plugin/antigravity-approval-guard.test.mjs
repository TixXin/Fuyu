import assert from "node:assert/strict";
import fs, { existsSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { syncBuiltinESMExports } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { apply } from "../../../plugins/v3/official/antigravity-approval/src/host.ts";
import { signReply, signRequest } from "../../../plugins/v3/official/antigravity-approval/src/hookAuth.ts";
import { HOOK_TIMEOUT_SECONDS, RELAY_WAIT_MS, layoutOf } from "../../../plugins/v3/official/antigravity-approval/src/install.ts";
import { METHODS } from "../../../plugins/v3/official/antigravity-approval/src/model.ts";
import { isReadOnly, passesQuietly } from "../../../plugins/v3/official/antigravity-approval/src/policy.ts";
import { TRIAGE_TIMEOUT_MS } from "../../../plugins/v3/official/antigravity-approval/src/triage.ts";
import { runOfficialHost } from "./officialHostHarness.mjs";

const ISLAND_ANSWER_MS = 120_000;

test("commands whose arguments write or run something else are asked about", () => {
  for (const command of [
    "env X=1 make",
    "git remote add origin https://example.com/a.git",
    "git diff --output=changes.txt",
    "sort -oout.txt in.txt",
    "sort --output=out.txt in.txt",
    "sed -ni p notes.txt",
    "sed --in-place s/a/b/ notes.txt",
    "sed 's/a/b/w out.txt' notes.txt",
    "find . -fprint list.txt",
    "date 010100002030",
    "hostname other-name",
    "uniq in.txt out.txt",
    "tree -o out.txt",
    "rg --pre ./tool foo",
    "Get-Content (New-Item notes.txt)",
    "PAGER=./tool git log",
  ]) {
    assert.equal(isReadOnly(command), false, command);
  }
});

test("the everyday reading forms of the same commands still pass quietly", () => {
  for (const command of [
    "env",
    "git remote -v",
    "git diff --stat HEAD~1",
    "sort -k2 -t, in.txt",
    "Get-Process | sort -Property CPU",
    "sed -n '1,20p' notes.txt",
    "sed -e 's/foo/new/g' notes.txt",
    "find . \\( -name a -o -name b \\)",
    "date +%F",
    "hostname",
    "uniq -c in.txt",
    "tree -L 2",
    "rg --pretty foo",
  ]) {
    assert.equal(isReadOnly(command), true, command);
  }
});

test("reading a credential location is asked about even though it only reads", () => {
  const options = { skipReadOnly: true, allowPrefixes: [] };
  assert.equal(passesQuietly("cat ~/.ssh/config", options), false);
  assert.equal(passesQuietly("cat README.md", options), true);
});

test("the hook waits longer than triage plus the time the island gives to answer", () => {
  assert.ok(RELAY_WAIT_MS > TRIAGE_TIMEOUT_MS + ISLAND_ANSWER_MS);
  assert.ok(HOOK_TIMEOUT_SECONDS * 1000 > RELAY_WAIT_MS);
});

function startInFakeHome(t, approvals) {
  const home = mkdtempSync(join(tmpdir(), "fuyu-agy-home-"));
  mkdirSync(join(home, ".gemini"));
  const before = { HOME: process.env.HOME, USERPROFILE: process.env.USERPROFILE };
  process.env.HOME = home;
  process.env.USERPROFILE = home;
  let dispose = async () => {};
  const host = runOfficialHost(t, apply, {
    services: { "approvals/v1": approvals, "ai/v1": { status: async () => ({ ready: false, local: false }) } },
    extras: { effect: (start) => (dispose = start()) },
  });
  t.after(async () => {
    await dispose();
    for (const [key, value] of Object.entries(before)) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
    rmSync(home, { recursive: true, force: true });
  });
  return { host, layout: layoutOf(home) };
}

async function ask(layout, command) {
  const { port, key } = JSON.parse(fs.readFileSync(layout.target, "utf8"));
  const body = JSON.stringify({ conversationId: "c", toolCall: { name: "run_command", args: { CommandLine: command } } });
  const response = await fetch(`http://127.0.0.1:${port}/pre-tool-use`, { method: "POST", headers: { "x-fuyu-key": key }, body });
  return response.text();
}

test("one failed clean-up of the hook folder does not lock the settings page", async (t) => {
  const { host, layout } = startInFakeHome(t, { submit: async () => ({ decision: "ask" }) });
  await host.call(METHODS.setConfig, { mode: "strict" });
  const broken = t.mock.method(fs, "rmSync", () => {
    throw Object.assign(new Error("busy"), { code: "EPERM" });
  });
  syncBuiltinESMExports();
  try {
    await host.call(METHODS.setConfig, { mode: "turbo" });
  } finally {
    broken.mock.restore();
    syncBuiltinESMExports();
  }
  assert.equal((await host.call(METHODS.state)).installed, false);
  const again = await host.call(METHODS.setConfig, { mode: "strict" });
  assert.equal(again.installed, true);
  await host.call(METHODS.setConfig, { mode: "turbo" });
  assert.equal(existsSync(layout.dir), false);
});

test("the approvals-are-off notice goes away once approvals are on", async (t) => {
  let on = false;
  const answer = (value) => async () => {
    if (!on) throw Object.assign(new Error("off"), { code: "not-ready" });
    return value;
  };
  const { host, layout } = startInFakeHome(t, { submit: answer({ decision: "ask" }), list: answer({ items: [] }) });
  await host.call(METHODS.setConfig, { mode: "strict" });
  await ask(layout, "npm install");
  assert.equal((await host.call(METHODS.state)).problem, "no-approvals");
  on = true;
  assert.equal((await host.call(METHODS.state)).problem, null);
});

test("the plugin answers a signed request once, refuses a wrong one and still answers a hook from before the update", async (t) => {
  const { host, layout } = startInFakeHome(t, { submit: async () => ({ decision: "allow" }) });
  await host.call(METHODS.setConfig, { mode: "strict" });
  const { port, key } = JSON.parse(fs.readFileSync(layout.target, "utf8"));
  const body = JSON.stringify({ conversationId: "c", toolCall: { name: "run_command", args: { CommandLine: "npm install" } } });
  const send = (headers) => fetch(`http://127.0.0.1:${port}/pre-tool-use`, { method: "POST", headers, body });
  const nonce = "0123456789abcdef".repeat(2);
  const headers = { "x-fuyu-nonce": nonce, "x-fuyu-signature": signRequest(key, nonce, body) };

  const first = await send(headers);
  const text = await first.text();
  assert.equal(text, '{"decision":"allow"}');
  assert.equal(first.headers.get("x-fuyu-signature"), signReply(key, nonce, body, text));
  assert.equal((await send(headers)).status, 404);
  const other = "f".repeat(32);
  assert.equal((await send({ "x-fuyu-nonce": other, "x-fuyu-signature": signRequest("other", other, body) })).status, 404);
  assert.equal((await send({ "x-fuyu-nonce": other, "x-fuyu-signature": signRequest(key, other, "{}") })).status, 404);
  assert.equal((await send({})).status, 404);
  assert.equal((await send({ "x-fuyu-key": "other" })).status, 404);
  assert.equal(await ask(layout, "npm install"), '{"decision":"allow"}');
});
