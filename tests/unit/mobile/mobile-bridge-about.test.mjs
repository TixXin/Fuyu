import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { createHandlers, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { bridgeVersions, parseDesktopVersion, readBridgeVersion } from "../../../plugins/v3/official/mobile-bridge/src/versionInfo.ts";
import { createHandlers as createFakeHandlers, createState, readFakeBridgeVersion } from "../../../scripts/mobile/fake-desktop/handlers.mjs";
import { extractDesktopVersion, formatDiagnosticsReport } from "../../../src/mobile/src/core/diagnosticsReport.ts";

const pkg = JSON.parse(readFileSync(new URL("../../../plugins/v3/official/mobile-bridge/package.json", import.meta.url), "utf8"));

const stubServices = () => ({
  agents: { sessions: async () => ({ sessions: [], others: [] }), on: () => () => undefined },
  transcript: { tail: async () => ({ messages: [], nextCursor: null, hasMore: false }), toolOutput: async () => ({}), subscribe: async () => undefined, unsubscribe: async () => undefined, on: () => () => undefined },
  control: { capabilities: async () => ({}), sendPrompt: async () => ({ accepted: true }), interrupt: async () => ({ stopped: true }) },
  approvals: { list: async () => ({ approvals: [], at: 0 }), decide: async () => ({ accepted: true }), permission: async () => ({ decideGrant: "deny-only" }), attend: async () => ({}), on: () => () => undefined },
  todos: { list: async () => ({ todos: [] }), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: () => () => undefined },
  system: { setKeepAwake: async () => ({}) },
  appearance: { get: async () => ({ jellyfishStyle: "vector" }), on: () => () => undefined },
});

const stubConfig = () => ({
  enabled: true,
  desktopName: "Studio",
  port: 47899,
  lan: true,
  discoverable: false,
  relayMode: "off",
  relayUrl: "",
  pushMode: "off",
  pushGatewayUrl: "",
  allowDesktopControl: false,
  keepAwake: false,
});

test("parseDesktopVersion reads --app-version in both forms and omits missing values", () => {
  assert.equal(parseDesktopVersion(["node", "main.mjs", "--app-version", "0.3.18-beta.2"]), "0.3.18-beta.2");
  assert.equal(parseDesktopVersion(["node", "main.mjs", "--app-version=0.4.0"]), "0.4.0");
  assert.equal(parseDesktopVersion(["node", "main.mjs", "--app-version", "   "]), undefined);
  assert.equal(parseDesktopVersion(["node", "main.mjs"]), undefined);
});

test("readBridgeVersion reads package.json version and bridgeVersions combines both", () => {
  assert.equal(readBridgeVersion(), pkg.version);
  assert.equal(readBridgeVersion(new URL("./nonexistent-package.json", import.meta.url)), undefined);
  assert.deepEqual(bridgeVersions(["node", "main.mjs", "--app-version", "0.3.18"]), {
    desktopVersion: "0.3.18",
    bridgeVersion: pkg.version,
  });
  assert.deepEqual(bridgeVersions(["node", "main.mjs"]), { bridgeVersion: pkg.version });
});

test("desktop.about includes optional desktopVersion and bridgeVersion when provided and omits them when absent", async () => {
  const services = stubServices();
  const fanout = new TranscriptFanout(services);
  const withVersions = createHandlers(services, fanout, stubConfig, () => "Studio", {}, { desktopVersion: "0.3.18-beta.2", bridgeVersion: "0.22.1" });
  const about = await withVersions["desktop.about"]({}, {});
  assert.equal(about.desktopVersion, "0.3.18-beta.2");
  assert.equal(about.bridgeVersion, "0.22.1");

  const extracted = extractDesktopVersion(about);
  assert.deepEqual(extracted, { protocolVersion: 1, desktopVersion: "0.3.18-beta.2" });
  const report = formatDiagnosticsReport({
    state: "online",
    link: "lan",
    linkMode: "auto",
    latencyMs: 10,
    protocolVersion: extracted.protocolVersion,
    appVersion: "0.1.0",
    desktopVersion: extracted.desktopVersion,
    recentErrors: [],
  });
  assert.match(report, /Desktop version: 0\.3\.18-beta\.2/);

  const withoutVersions = createHandlers(services, fanout, stubConfig, () => "Studio");
  const legacy = await withoutVersions["desktop.about"]({}, {});
  assert.equal("desktopVersion" in legacy, false);
  assert.equal("bridgeVersion" in legacy, false);
  assert.deepEqual(extractDesktopVersion(legacy), { protocolVersion: 1, desktopVersion: null });

  const bridgeOnly = createHandlers(services, fanout, stubConfig, () => "Studio", {}, { bridgeVersion: "0.22.1" });
  const onlyBridge = await bridgeOnly["desktop.about"]({}, {});
  assert.equal("desktopVersion" in onlyBridge, false);
  assert.equal(onlyBridge.bridgeVersion, "0.22.1");
  assert.deepEqual(extractDesktopVersion(onlyBridge), { protocolVersion: 1, desktopVersion: "0.22.1" });
});

test("readFakeBridgeVersion reads mobile-bridge package.json dynamically and handles missing files", () => {
  assert.equal(readFakeBridgeVersion(), pkg.version);
  const dir = mkdtempSync(join(tmpdir(), "fuyu-fake-bridge-ver-"));
  try {
    const manifest = join(dir, "package.json");
    writeFileSync(manifest, JSON.stringify({ version: "9.8.7" }), "utf8");
    assert.equal(readFakeBridgeVersion(manifest), "9.8.7");
    assert.equal(readFakeBridgeVersion(join(dir, "missing.json")), undefined);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("fake-desktop returns version fields in normal scenario and omits them in old scenario", async () => {
  const noopEvents = { appended: () => undefined, closed: () => undefined, todos: () => undefined };
  const normal = createFakeHandlers(createState("normal", "Fake Mac"), noopEvents);
  const normalAbout = await normal["desktop.about"]({}, {});
  assert.equal(typeof normalAbout.desktopVersion, "string");
  assert.equal(normalAbout.bridgeVersion, pkg.version);

  const old = createFakeHandlers(createState("old", "Old Mac"), noopEvents);
  const oldAbout = await old["desktop.about"]({}, {});
  assert.equal("desktopVersion" in oldAbout, false);
  assert.equal("bridgeVersion" in oldAbout, false);
});
