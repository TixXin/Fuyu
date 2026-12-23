import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { createTestHost } from "@fuyu/plugin-base/testing";
import { build, installPackage, pack } from "@fuyu/plugin-cli";
import { aiV1, approvalsV1 } from "@fuyu/plugin-services";
import { installed, layoutOf } from "../../../plugins/v3/official/antigravity-approval/src/install.ts";
import { commitConfigPatch, DEFAULT_CONFIG, mergePrefixes, METHODS, STRICTEST_CONFIG } from "../../../plugins/v3/official/antigravity-approval/src/model.ts";
import { TEXT } from "../../../plugins/v3/official/antigravity-approval/src/text.ts";
import { apply } from "../../../plugins/v3/official/antigravity-approval/src/host.ts";
import { TRIAGE_TIMEOUT_MS } from "../../../plugins/v3/official/antigravity-approval/src/triage.ts";
import { runOfficialHost } from "./officialHostHarness.mjs";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/antigravity-approval", import.meta.url));
const PLUGIN_ID = "@fuyu/antigravity-approval";
const scratch = mkdtempSync(join(tmpdir(), "fuyu-agy-approval-host-"));
const cleanup = [];

after(async () => {
  for (const step of cleanup.reverse()) await step();
  rmSync(scratch, { recursive: true, force: true });
});

async function withFakeHome(tag, fn) {
  const home = join(scratch, `home-${tag}`);
  mkdirSync(join(home, ".gemini"), { recursive: true });
  const prevHome = process.env.HOME;
  const prevProfile = process.env.USERPROFILE;
  process.env.HOME = home;
  process.env.USERPROFILE = home;
  try {
    return await fn(home, layoutOf(home));
  } finally {
    if (prevHome === undefined) delete process.env.HOME;
    else process.env.HOME = prevHome;
    if (prevProfile === undefined) delete process.env.USERPROFILE;
    else process.env.USERPROFILE = prevProfile;
  }
}

function runRelay(relay, input) {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [relay], { stdio: ["pipe", "pipe", "inherit"] });
    let out = "";
    child.stdout.on("data", (chunk) => (out += chunk));
    child.on("close", (code) => resolve({ code, out }));
    child.stdin.end(input);
  });
}

function toolPayload(command, extra = {}) {
  return JSON.stringify({
    conversationId: "conv-1",
    cwd: "/repo",
    toolCall: { name: "default_api__run_command", args: { CommandLine: command } },
    ...extra,
  });
}

async function waitRunning(host) {
  const deadline = Date.now() + 5000;
  while (Date.now() < deadline && host.status().find((entry) => entry.id === PLUGIN_ID)?.state !== "running") {
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  assert.equal(host.status().find((entry) => entry.id === PLUGIN_ID)?.state, "running");
}

test("damaged settings without a backup turn the strictest mode on and say so until a mode is picked", async (t) => {
  await withFakeHome("lost", async () => {
    for (const lost of [true, false]) {
      const dataDir = mkdtempSync(join(scratch, "lost-"));
      if (lost) writeFileSync(join(dataDir, "config.json"), "{ half");
      const disposers = [];
      const host = runOfficialHost(t, apply, { dataDir, services: { "approvals/v1": {}, "ai/v1": { status: async () => ({ ready: false, local: false }) } }, extras: { effect: (run) => disposers.push(run()) } });
      try {
        const opened = await host.call(METHODS.state);
        assert.deepEqual([opened.settingsLost, opened.config.mode, opened.config.skipReadOnly, opened.config.followCliRules], lost ? [true, "strict", true, false] : [false, "turbo", true, true]);
        const picked = await host.call(METHODS.setConfig, { mode: "turbo" });
        assert.deepEqual([picked.settingsLost, picked.config.mode], [false, "turbo"]);
      } finally {
        for (const dispose of disposers) await dispose();
      }
    }
  });
});

test("fresh market install without dataDir saves settings atomically, opens the local port, and restores mode across host restart", async () => {
  const packed = await pack(PLUGIN_DIR, {
    official: true,
    allowExperimental: false,
    outDir: join(scratch, "built-fresh"),
    packDir: join(scratch, "packed-fresh"),
  });
  const hostDir = join(scratch, "market-fresh");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  const dataDir = join(hostDir, "data", "@fuyu", "antigravity-approval");
  assert.equal(existsSync(dataDir), false);

  await withFakeHome("fresh", async (_home, layout) => {
    let host = await startHost({ dir: hostDir, appVersion: "0.4.0", watch: false });
    try {
      await host.settle();
      await waitRunning(host);
      const call = (method, params) => host.ctx.clients.call(PLUGIN_ID, method, params, "settings");

      const initial = await call(METHODS.state);
      assert.deepEqual(initial.config, DEFAULT_CONFIG);
      assert.equal(initial.installed, false);
      assert.equal(installed(layout), false);
      assert.equal(existsSync(dataDir), false);

      const saved = await call(METHODS.setConfig, { mode: "strict", allowPrefixes: ["pnpm test"] });
      assert.equal(saved.config.mode, "strict");
      assert.deepEqual(saved.config.allowPrefixes, ["pnpm test"]);
      assert.equal(saved.installed, true);
      assert.equal(installed(layout), true);
      assert.equal(existsSync(join(dataDir, "config.json")), true);
      assert.deepEqual(
        readdirSync(dataDir).filter((name) => name.endsWith(".tmp")),
        [],
      );
      const targetBefore = JSON.parse(readFileSync(layout.target, "utf8"));
      assert.ok(Number.isInteger(targetBefore.port) && targetBefore.port > 0);
    } finally {
      await host.stop();
    }

    assert.equal(installed(layout), false);

    host = await startHost({ dir: hostDir, appVersion: "0.4.0", watch: false });
    let approvalsProvider = null;
    try {
      const submitted = [];
      approvalsProvider = host.ctx.services.provide(approvalsV1, {
        list: async () => ({ items: [] }),
        decide: async () => ({}),
        permission: async () => ({}),
        attend: async () => ({}),
        submit: async (req) => {
          submitted.push(req);
          return { decision: "allow" };
        },
      });
      await host.settle();
      await waitRunning(host);
      const afterRestart = await host.ctx.clients.call(PLUGIN_ID, METHODS.state, undefined, "settings");
      assert.equal(afterRestart.config.mode, "strict");
      assert.deepEqual(afterRestart.config.allowPrefixes, ["pnpm test"]);
      assert.equal(afterRestart.installed, true);
      assert.equal(installed(layout), true);
      const targetAfter = JSON.parse(readFileSync(layout.target, "utf8"));
      assert.ok(Number.isInteger(targetAfter.port) && targetAfter.port > 0);

      assert.deepEqual(await runRelay(layout.relay, toolPayload("git status --short")), { code: 0, out: "" });
      assert.deepEqual(await runRelay(layout.relay, toolPayload("pnpm test --filter x")), { code: 0, out: "" });
      assert.equal(submitted.length, 0);

      assert.deepEqual(await runRelay(layout.relay, toolPayload("npm install")), { code: 0, out: '{"decision":"allow"}' });
      assert.equal(submitted.length, 1);
      assert.equal(submitted[0].toolInput.command, "npm install");
    } finally {
      if (approvalsProvider) await approvalsProvider.dispose();
      await host.stop();
    }
  });
});

test("save failure throws back to caller without mutating active config, rolls back settings UI state, and shows saveFailed reason", async () => {
  const built = await build(PLUGIN_DIR, {
    official: true,
    allowExperimental: false,
    outDir: join(scratch, "built-fail"),
  });
  await withFakeHome("save-fail", async (_home, layout) => {
    const host = await createTestHost({ plugin: built.outDir });
    cleanup.push(() => host.stop());
    mkdirSync(join(host.dir, "data", "@fuyu"), { recursive: true });
    writeFileSync(host.dataDir, "blocker-file", "utf8");

    const callHost = (method, params) => host.call(method, params, { window: "settings" });
    const outcome = await commitConfigPatch(callHost, DEFAULT_CONFIG, { mode: "strict" });
    assert.equal(outcome.ok, false);
    assert.deepEqual(outcome.config, DEFAULT_CONFIG);
    assert.ok(outcome.error.length > 0);
    assert.match(TEXT["zh-CN"].saveFailed(outcome.error), /^没保存成功：.+/);
    assert.ok(TEXT["zh-CN"].saveFailed(outcome.error).includes(outcome.error));
    assert.match(TEXT.en.saveFailed(outcome.error), /^Couldn't save settings: .+/);

    const state = await callHost(METHODS.state);
    assert.deepEqual(state.config, DEFAULT_CONFIG);
    assert.equal(state.installed, false);
    assert.equal(installed(layout), false);
  });
});

test("lines typed against an old list are joined with the list that came back", () => {
  assert.deepEqual(mergePrefixes([], ["pnpm test"], ["ls", "git status"]), ["ls", "git status", "pnpm test"]);
  assert.deepEqual(mergePrefixes(["ls", "rm"], ["ls", "pnpm test"], ["ls", "rm", "git status"]), ["ls", "git status", "pnpm test"]);
  assert.deepEqual(mergePrefixes(["ls"], ["ls", "du"], ["ls"]), ["ls", "du"]);
  assert.deepEqual(mergePrefixes(["ls"], [], ["ls"]), []);
});

test("corrupted config files without a backup fall back to the strictest mode", async () => {
  const built = await build(PLUGIN_DIR, {
    official: true,
    allowExperimental: false,
    outDir: join(scratch, "built-corrupt"),
  });
  const cases = [
    ["half-json", '{"mode":"strict","allowPrefixes":["rm"'],
    ["empty", ""],
    ["null-json", "null"],
    ["array-json", '["strict"]'],
    ["unknown-mode", JSON.stringify({ mode: "unknown" })],
    ["bad-fields", JSON.stringify({ mode: "unknown", skipReadOnly: "no", followCliRules: 1, allowPrefixes: "rm -rf", allowCloudAi: "true" })],
  ];
  for (const [label, content] of cases) {
    await withFakeHome(`corrupt-${label}`, async (_home, layout) => {
      const host = await createTestHost({
        plugin: built.outDir,
        data: { "config.json": content },
      });
      try {
        const state = await host.call(METHODS.state, undefined, { window: "settings" });
        assert.deepEqual(state.config, STRICTEST_CONFIG, label);
        assert.equal(state.settingsLost, true, label);
        assert.equal(state.installed, true, label);
      } finally {
        await host.stop();
      }
      assert.equal(installed(layout), false, label);
    });
  }
});

test("approval decisions, triage timeout, service errors and disconnects keep their fail-open and high-risk contracts", async () => {
  const built = await build(PLUGIN_DIR, {
    official: true,
    allowExperimental: false,
    outDir: join(scratch, "built-contracts"),
  });
  await withFakeHome("contracts", async (_home, layout) => {
    let nextDecision = { decision: "deny", message: "blocked" };
    let throwNotReady = false;
    let hangAi = false;
    let releaseHungAi = null;
    let aiLocal = true;
    const aiAsked = [];
    const host = await createTestHost({
      plugin: built.outDir,
      services: [
        [
          approvalsV1,
          {
            submit: async () => {
              if (throwNotReady) throw Object.assign(new Error("off"), { code: "not-ready" });
              return nextDecision;
            },
          },
        ],
        [
          aiV1,
          {
            status: async () => ({ ready: true, local: aiLocal }),
            ask: ({ messages }) => {
              aiAsked.push(messages[0]?.text ?? "");
              if (hangAi) {
                return new Promise((resolve) => {
                  releaseHungAi = resolve;
                });
              }
              return Promise.resolve({ text: "LOW" });
            },
          },
        ],
      ],
    });
    cleanup.push(() => host.stop());

    await host.call(METHODS.setConfig, { mode: "triage" }, { window: "settings" });
    assert.equal(installed(layout), true);

    assert.deepEqual(await runRelay(layout.relay, toolPayload("rm -rf dist")), {
      code: 0,
      out: '{"decision":"deny","reason":"blocked"}',
    });
    assert.equal(aiAsked.length, 0);

    aiLocal = false;
    nextDecision = { decision: "ask" };
    assert.deepEqual(await runRelay(layout.relay, toolPayload("pnpm build")), { code: 0, out: "" });
    assert.equal(aiAsked.length, 0);

    aiLocal = true;
    assert.deepEqual(await runRelay(layout.relay, toolPayload("pnpm build")), { code: 0, out: "" });
    assert.equal(aiAsked.length, 1);

    hangAi = true;
    const hungRelay = runRelay(layout.relay, toolPayload("cargo build"));
    const waitTimer = Date.now() + 3000;
    while (Date.now() < waitTimer && host.clock.pending() === 0) {
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    assert.ok(host.clock.pending() > 0);
    const timer = host.clock.first();
    assert.equal(timer.at - host.clock.now(), TRIAGE_TIMEOUT_MS);
    host.clock.fire(timer);
    assert.deepEqual(await hungRelay, { code: 0, out: "" });
    releaseHungAi?.({ text: "LOW" });
    await host.idle();

    hangAi = false;
    await host.call(METHODS.setConfig, { mode: "strict" }, { window: "settings" });
    throwNotReady = true;
    assert.deepEqual(await runRelay(layout.relay, toolPayload("npm publish")), { code: 0, out: "" });
    const afterNotReady = await host.call(METHODS.state, undefined, { window: "settings" });
    assert.equal(afterNotReady.problem, "no-approvals");

    const savedRelay = readFileSync(layout.relay, "utf8");
    const savedTarget = readFileSync(layout.target, "utf8");
    await host.stop();
    const deadDir = join(scratch, "dead-relay");
    mkdirSync(deadDir, { recursive: true });
    writeFileSync(join(deadDir, "relay.mjs"), savedRelay, "utf8");
    writeFileSync(join(deadDir, "relay.json"), savedTarget, "utf8");
    assert.deepEqual(await runRelay(join(deadDir, "relay.mjs"), toolPayload("npm install")), { code: 0, out: "" });
  });
});

test("the real hook script gets a signed answer when the plugin host stops while a command waits", async () => {
  const built = await build(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "built-stop") });
  await withFakeHome("stop", async (_home, layout) => {
    let shown = 0;
    const host = await createTestHost({
      plugin: built.outDir,
      services: [
        [approvalsV1, { submit: () => { shown += 1; return new Promise(() => {}); } }],
        [aiV1, { status: async () => ({ ready: false, local: false }) }],
      ],
    });
    await host.call(METHODS.setConfig, { mode: "strict" }, { window: "settings" });
    const waiting = runRelay(layout.relay, toolPayload("npm install"));
    const deadline = Date.now() + 5000;
    while (shown === 0 && Date.now() < deadline) await new Promise((resolve) => setTimeout(resolve, 20));
    assert.equal(shown, 1);
    await host.stop();
    const { code, out } = await waiting;
    assert.equal(code, 0);
    assert.equal(JSON.parse(out).decision, "deny");
    assert.match(JSON.parse(out).reason, /stopped or restarted/);
    assert.equal(installed(layout), false);
  });
});
