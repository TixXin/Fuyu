import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { createHandlers, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { createHandlers as createFakeHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";

const SRC = fileURLToPath(new URL("../../../plugins/v3/official/mobile-bridge/src/", import.meta.url));
const PROCESS = /child_process|\b(?:spawn|spawnSync|execFile|execFileSync|execSync|fork)\s*\(|(?:^|[^.\w])exec\s*\(|\brequire\s*\(|createRequire|Bun\.spawn|Deno\.Command/;
const IMPORT = /(?:from\s*|import\s*\(\s*|import\s+)(['"])([^'"]+)\1/g;

function sources(dir, found = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) sources(path, found);
    else if (/\.(tsx?|mjs|js)$/.test(entry.name)) found.push(path);
  }
  return found;
}

const stubServices = () => ({
  agents: { sessions: async () => ({ sessions: [], others: [] }), on: () => () => undefined },
  transcript: { tail: async () => ({ messages: [], nextCursor: null, hasMore: false }), toolOutput: async () => ({}), subscribe: async () => undefined, unsubscribe: async () => undefined, on: () => () => undefined },
  control: { capabilities: async () => ({}), sendPrompt: async () => ({ accepted: true }), interrupt: async () => ({ stopped: true }) },
  approvals: { list: async () => ({ approvals: [], at: 0 }), decide: async () => ({ accepted: true }), permission: async () => ({ decideGrant: "deny-only" }), attend: async () => ({}), on: () => () => undefined },
  todos: { list: async () => ({ todos: [] }), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: () => () => undefined },
  system: { setKeepAwake: async () => ({}) },
  appearance: { get: async () => ({ jellyfishStyle: "vector" }), on: () => () => undefined },
});

test("the phone bridge starts no process: nothing imports or names child_process, spawn or exec, or a session git module", () => {
  const offenders = [];
  for (const file of sources(SRC)) {
    const text = readFileSync(file, "utf8");
    for (const match of text.matchAll(IMPORT)) {
      if (/(^|\/)(node:)?child_process$/.test(match[2]) || /sessionGit/i.test(match[2])) offenders.push(`${file}: ${match[2]}`);
    }
  }
  assert.deepEqual(offenders, []);
  const spawning = [];
  for (const file of sources(SRC)) {
    const text = readFileSync(file, "utf8");
    if (PROCESS.test(text)) spawning.push(file);
  }
  assert.deepEqual(spawning, []);
  assert.deepEqual(sources(SRC).filter((file) => /sessionGit/i.test(file)), []);
});

test("neither the real bridge nor the fake computer offers git.status or git.diff", async () => {
  const config = () => ({ enabled: true, desktopName: "Studio", port: 47899, lan: true, discoverable: false, relayMode: "off", relayUrl: "", pushMode: "off", pushGatewayUrl: "", allowDesktopControl: false, keepAwake: false });
  const services = stubServices();
  const real = createHandlers(services, new TranscriptFanout(services), config, () => "Studio");
  const about = await real["desktop.about"]({}, {});
  assert.ok(about.methods.includes("agents.sessions"));
  assert.deepEqual([...about.methods, ...Object.keys(real)].filter((name) => name.startsWith("git.")), []);
  for (const scenario of ["normal", "edits", "old", "empty"]) {
    const fake = createFakeHandlers(createState(scenario, "x"), {});
    const fakeAbout = await fake["desktop.about"]({}, {});
    assert.deepEqual([...fakeAbout.methods, ...Object.keys(fake)].filter((name) => name.startsWith("git.")), [], scenario);
  }
});
