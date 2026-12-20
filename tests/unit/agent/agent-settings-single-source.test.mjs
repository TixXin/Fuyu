import assert from "node:assert/strict";
import test from "node:test";

const lib = await import("../../../src/desktop/ui/lib/settings/agentSettings.ts");
const feature = await import("../../../src/desktop/ui/features/agent-status/agentSettings.ts");

test("agent-status reuses the lib agent settings module instead of keeping its own copy", () => {
  const names = Object.keys(lib);
  assert.ok(names.includes("normalizeAgentSettings"));
  assert.ok(names.includes("DEFAULT_AGENT_SETTINGS"));
  assert.deepEqual(Object.keys(feature).sort(), names.slice().sort());
  for (const name of names) assert.strictEqual(feature[name], lib[name], name);
});

test("both entry points read old stored agent settings the same way", () => {
  const stored = { agentAlertWaiting: false, agentKeepAwake: true };
  const viaLib = lib.normalizeAgentSettings(stored);
  assert.deepEqual(feature.normalizeAgentSettings(stored), viaLib);
  assert.equal(viaLib.agentAlertApproval, false);
  assert.equal(viaLib.agentAlertQuestion, false);
});
