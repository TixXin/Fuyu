import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { LOG_FILE, REPEAT_MS, createErrorReports, errorCodeOf, normalizeEndpoint } from "../../../src/desktop/ui/features/updater/host/errorReports.mjs";
import { createMarketWorld } from "./market-v3-fixtures.mjs";

function make(options = {}) {
  const dir = mkdtempSync(join(tmpdir(), "error-reports-"));
  const clock = { now: Date.parse("2026-12-11T00:00:00Z") };
  const sent = [];
  const fetchImpl = async (url, init) => {
    sent.push({ url, init });
    return { ok: true };
  };
  const reports = createErrorReports({
    dataDir: dir, hostVersion: "0.3.17", platform: "macos", fetchImpl, now: () => clock.now,
    versionOf: (id) => (id === "@someone/clock" ? "1.2.0" : null), ...options,
  });
  return { dir, clock, sent, reports, cleanup: () => rmSync(dir, { recursive: true, force: true }) };
}

const secretError = Object.assign(new TypeError("token sk-123 for /Users/me/notes.txt"), { stack: "TypeError: token sk-123\n    at /Users/me/x.js:1:1" });

test("nothing is collected until the user turns it on", () => {
  const t = make();
  try {
    assert.equal(t.reports.record("@someone/clock", secretError), false);
    assert.deepEqual(t.reports.status(), { enabled: false, endpoint: "", count: 0, lastAt: null });
    assert.equal(existsSync(join(t.dir, LOG_FILE)), false);
    assert.equal(t.sent.length, 0);
  } finally {
    t.cleanup();
  }
});

test("a report holds the code, plugin version, host version and system, never the message or stack", () => {
  const t = make();
  try {
    t.reports.configure({ enabled: true });
    assert.equal(t.reports.record("@someone/clock", secretError), true);
    const [line] = readFileSync(join(t.dir, LOG_FILE), "utf8").trim().split("\n");
    assert.deepEqual(JSON.parse(line), { at: "2026-12-11T00:00:00.000Z", plugin: "@someone/clock", version: "1.2.0", host: "0.3.17", os: "macos", code: "TypeError" });
    assert.ok(!line.includes("sk-123") && !line.includes("/Users/me"));
  } finally {
    t.cleanup();
  }
});

test("only installed third-party plugins are reported, and the same error is kept once an hour", () => {
  const t = make();
  try {
    t.reports.configure({ enabled: true });
    assert.equal(t.reports.record("timer", secretError), false);
    assert.equal(t.reports.record("@someone/clock", secretError), true);
    assert.equal(t.reports.record("@someone/clock", secretError), false);
    t.clock.now += REPEAT_MS + 1;
    assert.equal(t.reports.record("@someone/clock", secretError), true);
    assert.equal(t.reports.status().count, 2);
  } finally {
    t.cleanup();
  }
});

test("with an https address the same small record is posted; without one it stays on this computer", () => {
  const t = make();
  try {
    t.reports.configure({ enabled: true });
    t.reports.record("@someone/clock", secretError);
    assert.equal(t.sent.length, 0);
    t.reports.configure({ endpoint: "https://reports.example/fuyu" });
    t.clock.now += REPEAT_MS + 1;
    t.reports.record("@someone/clock", Object.assign(new Error("x"), { code: "ECONNRESET" }));
    assert.equal(t.sent.length, 1);
    assert.equal(t.sent[0].url, "https://reports.example/fuyu");
    assert.equal(t.sent[0].init.method, "POST");
    assert.deepEqual(Object.keys(JSON.parse(t.sent[0].init.body)).sort(), ["at", "code", "host", "os", "plugin", "version"]);
    assert.equal(JSON.parse(t.sent[0].init.body).code, "ECONNRESET");
  } finally {
    t.cleanup();
  }
});

test("a failing or hanging endpoint never breaks the plugin host", async () => {
  const t = make({ fetchImpl: () => Promise.reject(new Error("offline")) });
  try {
    t.reports.configure({ enabled: true, endpoint: "https://reports.example/fuyu" });
    assert.equal(t.reports.record("@someone/clock", secretError), true);
    await new Promise((resolve) => setImmediate(resolve));
    assert.equal(t.reports.status().count, 1);
  } finally {
    t.cleanup();
  }
});

test("the address must be https and carry no password; export and clear work on the local log", () => {
  assert.equal(normalizeEndpoint("http://reports.example"), "");
  assert.equal(normalizeEndpoint("https://user:pw@reports.example"), "");
  assert.equal(normalizeEndpoint("not a url"), "");
  const t = make();
  try {
    assert.throws(() => t.reports.configure({ endpoint: "http://reports.example" }), TypeError);
    t.reports.configure({ enabled: true });
    t.reports.record("@someone/clock", secretError);
    const exported = t.reports.export();
    assert.equal(exported.count, 1);
    assert.equal(JSON.parse(exported.text).code, "TypeError");
    assert.equal(t.reports.clear().count, 0);
    assert.equal(t.reports.export().text, "");
    assert.equal(t.reports.status().enabled, true);
  } finally {
    t.cleanup();
  }
});

test("a damaged settings file means off", () => {
  const t = make();
  try {
    writeFileSync(join(t.dir, "error-reports.json"), "{ not json");
    assert.equal(t.reports.status().enabled, false);
    assert.equal(t.reports.record("@someone/clock", secretError), false);
  } finally {
    t.cleanup();
  }
});

test("error codes keep only a plain code or error class name", () => {
  assert.equal(errorCodeOf(Object.assign(new Error("x"), { code: "ERR_MODULE_NOT_FOUND" })), "ERR_MODULE_NOT_FOUND");
  assert.equal(errorCodeOf(Object.assign(new Error("x"), { code: "secret path /a/b" })), "Error");
  assert.equal(errorCodeOf(new RangeError("x")), "RangeError");
  assert.equal(errorCodeOf("a string"), "Error");
  assert.equal(errorCodeOf(null), "Error");
});

test("the market service reports plugin faults only after consent and answers the settings methods", async () => {
  const w = createMarketWorld("market-reports-");
  try {
    const { dataDir } = w;
    assert.deepEqual(await w.market.errorReports(), { enabled: false, endpoint: "", count: 0, lastAt: null });
    assert.equal(w.market.recordFault("@someone/clock", secretError), false);
    const next = await w.market.setErrorReports({ enabled: true });
    assert.equal(next.enabled, true);
    assert.ok(existsSync(join(dataDir, "error-reports.json")));
    await assert.rejects(w.market.setErrorReports({ endpoint: "http://reports.example" }), { code: "bad-params" });
    assert.deepEqual(await w.market.exportErrorReports(), { text: "", count: 0 });
  } finally {
    w.cleanup();
  }
});

test("the plugin host announces each plugin fault on the context where the updater listens", async () => {
  const dir = mkdtempSync(join(tmpdir(), "error-reports-host-"));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const host = await startHost({ dir, dataDir: join(dir, "data") });
  try {
    await host.settle();
    const heard = [];
    host.ctx.on("plugin-base/fault", (plugin, error) => heard.push([plugin, error.message]));
    host.fault("@someone/clock", new Error("boom"));
    assert.deepEqual(heard, [["@someone/clock", "boom"]]);
  } finally {
    await host.stop();
    rmSync(dir, { recursive: true, force: true });
  }
});
