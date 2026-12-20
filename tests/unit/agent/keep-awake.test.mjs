import assert from "node:assert/strict";
import { test } from "node:test";
import {
  formatRemainingMinutes,
  keepAwakeStatusText,
  manualOptionPayload,
  remainingMinutes,
  selectedManualOption,
  shouldKeepAwakeForAgents,
  shouldKeepAwakeForAgentsPolicy,
} from "../../../src/desktop/ui/features/agent-status/keep-awake/model.ts";
import { normalizeAgentSettings } from "../../../src/desktop/ui/lib/settings/agentSettings.ts";

const LABELS = {
  off: "Sleep allowed",
  agentOnly: "Awake while an Agent is active",
  manualIndefinite: "Manual keep awake (until off)",
  manualTimed: (remaining) => `Manual keep awake · ${remaining} left`,
  bothIndefinite: "Agent + manual keep awake",
  bothTimed: (remaining) => `Agent active + ${remaining} manual`,
  lessThanMinute: "< 1m",
  minutes: (minutes) => `${minutes}m`,
  hours: (hours) => `${hours}h`,
  hoursMinutes: (hours, minutes) => `${hours}h ${minutes}m`,
};

test("shouldKeepAwakeForAgents requires setting enabled and at least one active or waiting agent", () => {
  assert.equal(shouldKeepAwakeForAgents([{ phase: "running" }], false), false);
  assert.equal(shouldKeepAwakeForAgents([], true), false);
  assert.equal(shouldKeepAwakeForAgents([{ phase: "completed" }, { phase: "idle" }], true), false);
  assert.equal(shouldKeepAwakeForAgents([{ phase: "running" }], true), true);
  assert.equal(shouldKeepAwakeForAgents([{ phase: "waiting" }], true), true);
  assert.equal(shouldKeepAwakeForAgents([], true, true), true);
  assert.equal(shouldKeepAwakeForAgents([], false, true), false);
});

test("remainingMinutes and formatRemainingMinutes handle short, minute, hour and mixed durations", () => {
  assert.equal(remainingMinutes(null, 1_000), null);
  assert.equal(remainingMinutes(1_000 + 20_000, 1_000), 1);
  assert.equal(remainingMinutes(1_000, 5_000), 0);
  assert.equal(remainingMinutes(1_000 + 90 * 60_000, 1_000), 90);
  assert.equal(formatRemainingMinutes(0, LABELS), "< 1m");
  assert.equal(formatRemainingMinutes(1, LABELS), "< 1m");
  assert.equal(formatRemainingMinutes(25, LABELS), "25m");
  assert.equal(formatRemainingMinutes(60, LABELS), "1h");
  assert.equal(formatRemainingMinutes(120, LABELS), "2h");
  assert.equal(formatRemainingMinutes(95, LABELS), "1h 35m");
});

test("keepAwakeStatusText combines agent, manual timed, manual indefinite and expired states", () => {
  const now = 100_000;
  assert.equal(
    keepAwakeStatusText({ active: false, agentActive: false, manualActive: false, keepDisplay: false, manualExpiresAt: null }, now, LABELS),
    "Sleep allowed",
  );
  assert.equal(
    keepAwakeStatusText({ active: true, agentActive: true, manualActive: false, keepDisplay: false, manualExpiresAt: null }, now, LABELS),
    "Awake while an Agent is active",
  );
  assert.equal(
    keepAwakeStatusText({ active: true, agentActive: false, manualActive: true, keepDisplay: false, manualExpiresAt: null }, now, LABELS),
    "Manual keep awake (until off)",
  );
  assert.equal(
    keepAwakeStatusText({ active: true, agentActive: false, manualActive: true, keepDisplay: false, manualExpiresAt: now + 30 * 60_000 }, now, LABELS),
    "Manual keep awake · 30m left",
  );
  assert.equal(
    keepAwakeStatusText({ active: true, agentActive: true, manualActive: true, keepDisplay: true, manualExpiresAt: now + 120 * 60_000 }, now, LABELS),
    "Agent active + 2h manual",
  );
  assert.equal(
    keepAwakeStatusText({ active: true, agentActive: true, manualActive: true, keepDisplay: false, manualExpiresAt: now - 1 }, now, LABELS),
    "Awake while an Agent is active",
  );
});

test("manualOptionPayload and selectedManualOption map presets cleanly", () => {
  assert.deepEqual(manualOptionPayload("off"), { enabled: false, durationMinutes: null });
  assert.deepEqual(manualOptionPayload("30"), { enabled: true, durationMinutes: 30 });
  assert.deepEqual(manualOptionPayload("60"), { enabled: true, durationMinutes: 60 });
  assert.deepEqual(manualOptionPayload("120"), { enabled: true, durationMinutes: 120 });
  assert.deepEqual(manualOptionPayload("indefinite"), { enabled: true, durationMinutes: null });

  const now = 50_000;
  assert.equal(selectedManualOption({ active: false, agentActive: false, manualActive: false, keepDisplay: false, manualExpiresAt: null }, now), "off");
  assert.equal(selectedManualOption({ active: true, agentActive: false, manualActive: true, keepDisplay: false, manualExpiresAt: null }, now), "indefinite");
  assert.equal(selectedManualOption({ active: true, agentActive: false, manualActive: true, keepDisplay: false, manualExpiresAt: now + 20 * 60_000 }, now), "30");
  assert.equal(selectedManualOption({ active: true, agentActive: false, manualActive: true, keepDisplay: false, manualExpiresAt: now + 45 * 60_000 }, now), "60");
  assert.equal(selectedManualOption({ active: true, agentActive: false, manualActive: true, keepDisplay: false, manualExpiresAt: now + 115 * 60_000 }, now), "120");
});

test("shouldKeepAwakeForAgentsPolicy gates on scope, phone connection and battery", () => {
  const running = [{ phase: "running" }];
  assert.equal(
    shouldKeepAwakeForAgentsPolicy({
      sessions: running,
      enabled: true,
      scope: "mobileConnected",
      allowOnBattery: false,
      phoneConnected: false,
      onBattery: false,
    }),
    false,
  );
  assert.equal(
    shouldKeepAwakeForAgentsPolicy({
      sessions: running,
      enabled: true,
      scope: "mobileConnected",
      allowOnBattery: false,
      phoneConnected: true,
      onBattery: false,
    }),
    true,
  );
  assert.equal(
    shouldKeepAwakeForAgentsPolicy({
      sessions: running,
      enabled: true,
      scope: "mobileConnected",
      allowOnBattery: false,
      phoneConnected: true,
      onBattery: true,
    }),
    false,
  );
  assert.equal(
    shouldKeepAwakeForAgentsPolicy({
      sessions: running,
      enabled: true,
      scope: "mobileConnected",
      allowOnBattery: true,
      phoneConnected: true,
      onBattery: true,
    }),
    true,
  );
  assert.equal(
    shouldKeepAwakeForAgentsPolicy({
      sessions: running,
      enabled: true,
      scope: "always",
      allowOnBattery: false,
      phoneConnected: false,
      onBattery: false,
    }),
    true,
  );
  assert.equal(
    shouldKeepAwakeForAgentsPolicy({
      sessions: running,
      enabled: true,
      scope: "always",
      allowOnBattery: false,
      phoneConnected: false,
      onBattery: true,
    }),
    false,
  );
  assert.equal(
    shouldKeepAwakeForAgentsPolicy({
      sessions: [],
      enabled: true,
      scope: "mobileConnected",
      allowOnBattery: false,
      phoneConnected: true,
      onBattery: false,
      approvalPending: true,
    }),
    true,
  );
});

test("normalizeAgentSettings defaults keep-awake on for mobileConnected, migrates legacy true to always, and preserves explicit values", () => {
  const defaults = normalizeAgentSettings(undefined);
  assert.equal(defaults.agentKeepAwake, true);
  assert.equal(defaults.agentKeepAwakeScope, "mobileConnected");
  assert.equal(defaults.agentKeepAwakeOnBattery, false);
  assert.equal(defaults.agentKeepAwakeDisplay, false);

  const legacyEnabled = normalizeAgentSettings({ agentKeepAwake: true, agentKeepAwakeDisplay: true });
  assert.equal(legacyEnabled.agentKeepAwake, true);
  assert.equal(legacyEnabled.agentKeepAwakeScope, "always");
  assert.equal(legacyEnabled.agentKeepAwakeOnBattery, false);
  assert.equal(legacyEnabled.agentKeepAwakeDisplay, true);

  const explicitOff = normalizeAgentSettings({ agentKeepAwake: false, agentKeepAwakeScope: "always", agentKeepAwakeOnBattery: true });
  assert.equal(explicitOff.agentKeepAwake, false);
  assert.equal(explicitOff.agentKeepAwakeScope, "always");
  assert.equal(explicitOff.agentKeepAwakeOnBattery, true);
});
