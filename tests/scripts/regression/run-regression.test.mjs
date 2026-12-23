import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { PAGES, pageOutcome, passedChecks } from "../../../scripts/regression/run-regression.mjs";

test("each way a regression page reports its result is understood", () => {
  assert.equal(pageOutcome({ testResult: "passed" }), "passed");
  assert.equal(pageOutcome({ testResult: "failed" }), "failed");
  assert.equal(pageOutcome({ dataResult: "passed" }), "passed");
  assert.equal(pageOutcome({ text: "ALL PASS\nPASS a" }), "passed");
  assert.equal(pageOutcome({ text: "SOME FAILED\nFAIL a" }), "failed");
  assert.equal(pageOutcome({ text: "PASS a\nPASS b\n\n全部 2 项检查通过。" }), "passed");
  assert.equal(pageOutcome({ text: "PASS a\nFAIL Error: b" }), "failed");
});

test("a page that is still running has no outcome yet", () => {
  assert.equal(pageOutcome({}), null);
  assert.equal(pageOutcome({ text: "准备消息动画检查…" }), null);
  assert.equal(pageOutcome({ text: "PASS a\nPASS b" }), null);
});

test("passed checks are counted from PASS lines only", () => {
  assert.equal(passedChecks("PASS a\nPASS b\nFAIL c\n  PASS not at line start"), 2);
  assert.equal(passedChecks(""), 0);
});

test("every listed regression page exists", () => {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
  for (const page of PAGES) assert.ok(existsSync(path.join(root, "tests/regression", page.split("?")[0])), page);
});

test("each run gets free ports of its own", async () => {
  const { freePort } = await import("../../../scripts/regression/run-regression.mjs");
  const [a, b] = await Promise.all([freePort(), freePort()]);
  assert.ok(Number.isInteger(a) && a > 0 && Number.isInteger(b) && b > 0);
});

test("profiles left by a killed run are removed after a day, fresh ones and other folders stay", async () => {
  const { mkdtempSync, mkdirSync, rmSync, utimesSync, writeFileSync } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const { removeStaleProfiles } = await import("../../../scripts/regression/run-regression.mjs");
  const dir = mkdtempSync(path.join(tmpdir(), "fuyu-profiles-"));
  try {
    const now = Date.now();
    const old = new Date(now - 25 * 60 * 60 * 1000);
    for (const name of ["fly-regression-old", "fly-regression-new", "other-old"]) {
      mkdirSync(path.join(dir, name));
      writeFileSync(path.join(dir, name, "Local State"), "{}");
    }
    utimesSync(path.join(dir, "fly-regression-old"), old, old);
    utimesSync(path.join(dir, "other-old"), old, old);
    assert.deepEqual(removeStaleProfiles(dir, now), ["fly-regression-old"]);
    assert.equal(existsSync(path.join(dir, "fly-regression-old")), false);
    assert.equal(existsSync(path.join(dir, "fly-regression-new")), true);
    assert.equal(existsSync(path.join(dir, "other-old")), true);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("removing a closed browser's profile lets the other pages go on while a file in it is still held", async () => {
  const { mkdtempSync, rmSync } = await import("node:fs");
  const { spawn } = await import("node:child_process");
  const { once } = await import("node:events");
  const { tmpdir } = await import("node:os");
  const { removeProfile } = await import("../../../scripts/regression/run-regression.mjs");
  const profile = mkdtempSync(path.join(tmpdir(), "fly-regression-held-"));
  const holder = spawn(process.execPath, ["-e", "process.stdout.write('held'); setInterval(() => {}, 1000)"], { cwd: profile, stdio: ["ignore", "pipe", "ignore"] });
  try {
    await once(holder.stdout, "data");
    setTimeout(() => holder.kill(), 200);
    await removeProfile(profile);
    assert.equal(existsSync(profile), false);
  } finally {
    holder.kill();
    rmSync(profile, { recursive: true, force: true });
  }
});

test("DevTools pipe messages are split at NUL and a partial one waits for the rest", async () => {
  const { splitFrames } = await import("../../../scripts/regression/cdp.mjs");
  assert.deepEqual(splitFrames('{"id":1}\0{"id":2}\0{"id'), { frames: ['{"id":1}', '{"id":2}'], rest: '{"id' });
  assert.deepEqual(splitFrames('{"id'), { frames: [], rest: '{"id' });
  assert.deepEqual(splitFrames('{"id":3}\0'), { frames: ['{"id":3}'], rest: "" });
});

test("each page opens a fresh browser context before coverage hooks and navigation", async () => {
  const { runPage } = await import("../../../scripts/regression/run-regression.mjs");
  const calls = [];
  const session = {
    errors: ["left over from the last page"],
    freshPage: async () => {
      calls.push(["freshPage"]);
    },
    send: async (method, params) => {
      calls.push([method, params]);
      if (method !== "Runtime.evaluate") return {};
      return { result: { value: JSON.stringify({ testResult: "passed" }) } };
    },
  };
  const url = "http://127.0.0.1:5173/tests/regression/settings.html?test=1";
  const { outcome, errors } = await runPage(session, url, {
    beforeNavigate: async () => {
      calls.push(["beforeNavigate"]);
    },
  });
  assert.equal(outcome, "passed");
  assert.deepEqual(errors, []);
  assert.deepEqual(calls.slice(0, 3), [["freshPage"], ["beforeNavigate"], ["Page.navigate", { url }]]);
});

test("connect isolates each freshPage in its own browser context and drops previous context errors", async () => {
  const { EventEmitter } = await import("node:events");
  const { PassThrough } = await import("node:stream");
  const { connect } = await import("../../../scripts/regression/cdp.mjs");
  const toBrowser = new PassThrough();
  const fromBrowser = new PassThrough();
  const browser = Object.assign(new EventEmitter(), { stdio: [null, null, null, toBrowser, fromBrowser] });
  const seen = [];
  let seq = 0;
  let buf = "";
  toBrowser.setEncoding("utf8");
  toBrowser.on("data", (chunk) => {
    buf += chunk;
    const parts = buf.split("\0");
    buf = parts.pop();
    for (const frame of parts) {
      const msg = JSON.parse(frame);
      seen.push({ method: msg.method, params: msg.params, sessionId: msg.sessionId });
      let result = {};
      if (msg.method === "Target.getTargets") result = { targetInfos: [{ targetId: "t0", type: "page" }] };
      else if (msg.method === "Target.createBrowserContext") result = { browserContextId: `ctx-${++seq}` };
      else if (msg.method === "Target.createTarget") result = { targetId: `t-${seq}` };
      else if (msg.method === "Target.attachToTarget") result = { sessionId: `s-${msg.params.targetId}` };
      fromBrowser.write(`${JSON.stringify({ id: msg.id, result })}\0`);
    }
  });
  const session = await connect(browser, () => "", 5000);
  const setups = [];
  session.onFreshPage(async (s) => {
    setups.push(seen.length);
    await s.send("Emulation.setTimezoneOverride", { timezoneId: "Asia/Shanghai" });
  });
  await session.freshPage();
  fromBrowser.write(`${JSON.stringify({ method: "Runtime.exceptionThrown", sessionId: "s-t-1", params: { exceptionDetails: { text: "boom-1" } } })}\0`);
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(session.errors, ["boom-1"]);

  await session.freshPage();
  fromBrowser.write(`${JSON.stringify({ method: "Runtime.exceptionThrown", sessionId: "s-t-1", params: { exceptionDetails: { text: "stale-from-1" } } })}\0`);
  fromBrowser.write(`${JSON.stringify({ method: "Runtime.exceptionThrown", sessionId: "s-t-2", params: { exceptionDetails: { text: "boom-2" } } })}\0`);
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(session.errors, ["boom-2"]);
  assert.equal(setups.length, 2);

  const disposed = seen.filter((m) => m.method === "Target.disposeBrowserContext").map((m) => m.params.browserContextId);
  assert.deepEqual(disposed, ["ctx-1"]);
  const created = seen.filter((m) => m.method === "Target.createTarget").map((m) => m.params.browserContextId);
  assert.deepEqual(created, ["ctx-1", "ctx-2"]);
  const tzSessions = seen.filter((m) => m.method === "Emulation.setTimezoneOverride").map((m) => m.sessionId);
  assert.deepEqual(tzSessions, ["s-t-1", "s-t-2"]);
  session.close();
});

test("regression Vite server disables HMR so TSX modules never require a Fast Refresh preamble", async () => {
  const { regressionViteConfig, withRegressionVite } = await import("../../../scripts/regression/run-regression.mjs");
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
  assert.equal(regressionViteConfig(root, 4173).server.hmr, false);
  await withRegressionVite(root, "island/page-switch.html", async (base) => {
    const response = await fetch(`${base}island/page-switch.tsx`, { headers: { connection: "close" } });
    assert.equal(response.ok, true);
    const code = await response.text();
    assert.doesNotMatch(code, /can't detect preamble|\$RefreshReg\$/);
  }, { optimizeDeps: { noDiscovery: true } });
});
