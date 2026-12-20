import assert from "node:assert/strict";
import test from "node:test";
import {
  createQuotaAlertTracker,
  createUsageMonitor,
  normalizeUsageForPhone,
  readUsageForPhone,
  USAGE_STALE_MS,
} from "../../../plugins/v3/official/mobile-bridge/src/agentUsage.ts";
import { createHandlers, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { createHandlers as createFakeHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";
import {
  detectSessionQuotaStop,
  findProviderUsage,
  formatResetClock,
  formatUsagePercent,
  isQuotaErrorText,
  latestTranscriptErrorText,
  readAgentUsage,
  shouldShowSessionUsageBadge,
  supportsAgentUsage,
} from "../../../src/mobile/src/core/agentUsage.ts";
import { DemoClient } from "../../../src/mobile/src/core/demo/demoClient.ts";

const HOUR = 60 * 60_000;
const DAY = 24 * HOUR;

test("mobile-bridge normalizes desktop agents/v1 usage, drops empty shells and expired windows", () => {
  const now = 1_800_000_000_000;
  const answer = normalizeUsageForPhone(
    {
      claude: {
        updatedAt: now - 60_000,
        fiveHour: { name: "5-hour", used: 84.44, resetsAt: now + 2 * HOUR },
        sevenDay: { name: "7-day", used: 105, resetsAt: now + 3 * DAY },
        models: [],
        plan: "Max",
        source: "api",
        error: null,
      },
      codex: {
        updatedAt: now - 2 * HOUR,
        fiveHour: { name: "5-hour", used: 90, resetsAt: now - 10_000 },
        sevenDay: null,
        models: [],
        plan: null,
        source: "codex",
        error: null,
      },
      extra: {
        cursor: {
          updatedAt: now - USAGE_STALE_MS - 60_000,
          fiveHour: null,
          sevenDay: { name: "Weekly", used: 42, resetsAt: now + DAY },
          models: [],
          plan: "Pro",
          source: "cursor",
          error: null,
        },
        emptyAgent: {
          updatedAt: now,
          fiveHour: null,
          sevenDay: null,
          models: [],
          plan: null,
          source: "none",
          error: null,
        },
      },
    },
    now,
  );

  assert.equal(answer.readAt, now);
  assert.deepEqual(
    answer.agents.map((item) => item.provider),
    ["claudeCode", "cursor"],
  );
  assert.equal(answer.agents[0].fiveHour?.used, 84.4);
  assert.equal(answer.agents[0].sevenDay?.used, 100);
  assert.equal(answer.agents[0].plan, "Max");
  assert.equal(answer.agents[0].stale, undefined);
  assert.equal(answer.agents[1].stale, true);
  assert.equal(answer.agents[1].sevenDay?.used, 42);
});

test("readUsageForPhone degrades gracefully when host lacks agents.usage", async () => {
  const now = () => 1_800_000_000_000;
  const missing = await readUsageForPhone(null, now);
  assert.deepEqual(missing, { agents: [], readAt: now() });

  const unsupported = await readUsageForPhone(
    {
      usage: async () => {
        throw Object.assign(new Error("unknown"), { code: "unknown-method" });
      },
    },
    now,
  );
  assert.deepEqual(unsupported, { agents: [], readAt: now() });
});

test("createHandlers exposes agents.usage in desktop.about.methods and forwards normalized usage", async () => {
  const now = Date.now();
  let observed = null;
  const services = {
    agents: {
      sessions: async () => ({ sessions: [], others: [] }),
      usage: async () => ({
        claude: {
          updatedAt: now - 30_000,
          fiveHour: { name: "5-hour", used: 88, resetsAt: now + HOUR },
          sevenDay: null,
          models: [],
          plan: "Max",
          source: "api",
          error: null,
        },
        codex: null,
      }),
      on: () => () => undefined,
    },
    approvals: { list: async () => ({ approvals: [] }), on: () => () => undefined },
    transcript: { tail: async () => ({}), toolOutput: async () => ({}), subscribe: async () => ({}), unsubscribe: async () => ({}), on: () => () => undefined },
    control: { capabilities: async () => ({}), sendPrompt: async () => ({}), interrupt: async () => ({}), slashCommands: async () => ({ commands: [] }) },
    todos: { list: async () => ({}), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: () => () => undefined },
    appearance: { get: async () => ({}), on: () => () => undefined },
    context: null,
    system: { setKeepAwake: async () => ({}) },
  };
  const fanout = new TranscriptFanout(services);
  const handlers = createHandlers(
    services,
    fanout,
    () => ({ allowDesktopControl: false, keepAwake: false }),
    () => "Studio",
    {},
    {},
    undefined,
    (answer) => {
      observed = answer;
    },
  );
  const about = await handlers["desktop.about"]({}, {});
  assert.ok(about.methods.includes("agents.usage"));

  const usage = await handlers["agents.usage"]({}, {});
  assert.equal(usage.agents.length, 1);
  assert.equal(usage.agents[0].provider, "claudeCode");
  assert.equal(usage.agents[0].fiveHour?.used, 88);
  assert.deepEqual(observed, usage);
});

test("quota alert tracker emits low and exhausted transitions once per reset cycle and rearms on reset", () => {
  const tracker = createQuotaAlertTracker();
  const base = 1_800_000_000_000;
  const reset1 = base + 2 * HOUR;
  const reset2 = base + 7 * HOUR;

  const snap = (used, resetsAt, readAt) => ({
    readAt,
    agents: [
      {
        provider: "claudeCode",
        updatedAt: readAt,
        fiveHour: { name: "5-hour", used, resetsAt },
        sevenDay: null,
      },
    ],
  });

  assert.deepEqual(tracker.evaluate(snap(60, reset1, base), { seedOnly: true }), []);

  const low = tracker.evaluate(snap(82, reset1, base + 60_000));
  assert.equal(low.length, 1);
  assert.equal(low[0].level, "low");
  assert.equal(low[0].window, "fiveHour");
  assert.equal(low[0].used, 82);
  assert.equal(low[0].resetsAt, reset1);

  assert.deepEqual(tracker.evaluate(snap(89, reset1, base + 120_000)), []);

  const full = tracker.evaluate(snap(100, reset1, base + 180_000));
  assert.equal(full.length, 1);
  assert.equal(full[0].level, "exhausted");
  assert.equal(full[0].used, 100);

  assert.deepEqual(tracker.evaluate(snap(100, reset1, base + 240_000)), []);

  const nextCycle = tracker.evaluate(snap(81, reset2, base + 300_000));
  assert.equal(nextCycle.length, 1);
  assert.equal(nextCycle[0].level, "low");
  assert.equal(nextCycle[0].resetsAt, reset2);
});

test("usage monitor polls only when active or subscribed and emits change and quotaAlert events", async () => {
  let clock = 1_800_000_000_000;
  let active = false;
  let scheduledFn = null;
  let cancelledCount = 0;
  const snapshots = [
    {
      readAt: clock,
      agents: [{ provider: "claudeCode", updatedAt: clock, fiveHour: { name: "5-hour", used: 50, resetsAt: clock + HOUR }, sevenDay: null }],
    },
    {
      readAt: clock + 60_000,
      agents: [{ provider: "claudeCode", updatedAt: clock + 60_000, fiveHour: { name: "5-hour", used: 85, resetsAt: clock + HOUR }, sevenDay: null }],
    },
  ];
  let readIndex = 0;
  const changed = [];
  const emittedAlerts = [];
  const hookedAlerts = [];

  const monitor = createUsageMonitor({
    read: async () => snapshots[Math.min(readIndex++, snapshots.length - 1)],
    emitUsageChanged: (data) => changed.push(data),
    emitQuotaAlert: (event) => emittedAlerts.push(event),
    active: () => active,
    now: () => clock,
    schedule: (fn) => {
      scheduledFn = fn;
      return () => {
        if (scheduledFn === fn) scheduledFn = null;
        cancelledCount += 1;
      };
    },
  });

  monitor.sync();
  assert.equal(readIndex, 0);
  assert.equal(scheduledFn, null);

  const off = monitor.onQuotaAlert((event) => hookedAlerts.push(event));
  active = true;
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(readIndex, 1);
  assert.equal(emittedAlerts.length, 0);
  assert.ok(typeof scheduledFn === "function");

  clock += 60_000;
  scheduledFn();
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(changed.length, 1);
  assert.equal(emittedAlerts.length, 1);
  assert.equal(emittedAlerts[0].level, "low");
  assert.equal(hookedAlerts.length, 1);

  active = false;
  off();
  assert.equal(scheduledFn, null);
  assert.ok(cancelledCount >= 1);
  monitor.stop();
});

test("phone usage helpers filter empty entries, gate header badge at 80%, and format reset times", () => {
  assert.equal(supportsAgentUsage({ methods: ["desktop.about", "agents.usage"] }), true);
  assert.equal(supportsAgentUsage({ methods: ["desktop.about", "agents.sessions"] }), false);
  assert.equal(supportsAgentUsage(null), false);

  const now = new Date(2026, 11, 15, 14, 0, 0).getTime();
  const data = readAgentUsage(
    {
      readAt: now,
      agents: [
        { provider: "claude", updatedAt: now, fiveHour: { name: "5h", used: 79, resetsAt: now + 2 * HOUR }, sevenDay: { name: "7d", used: 81, resetsAt: now + DAY } },
        { provider: "codex", updatedAt: now, fiveHour: { name: "5h", used: 30, resetsAt: now + HOUR }, sevenDay: null },
        { provider: "empty", updatedAt: now, fiveHour: null, sevenDay: null, models: [] },
      ],
    },
    now,
  );
  assert.deepEqual(
    data.agents.map((item) => item.provider),
    ["claudeCode", "codex"],
  );

  const claude = findProviderUsage(data, "claudeCode");
  const codex = findProviderUsage(data, "codex");
  assert.equal(shouldShowSessionUsageBadge(claude)?.level, "warn");
  assert.equal(shouldShowSessionUsageBadge(claude)?.window.used, 81);
  assert.equal(shouldShowSessionUsageBadge(codex), null);
  assert.equal(formatUsagePercent(85.6), "86%");

  const sameDay = new Date(2026, 11, 15, 16, 30, 0).getTime();
  const tomorrow = new Date(2026, 11, 16, 4, 5, 0).getTime();
  const later = new Date(2026, 11, 19, 9, 0, 0).getTime();
  assert.equal(formatResetClock(sameDay, now, "zh"), "16:30");
  assert.equal(formatResetClock(sameDay, now, "en"), "16:30");
  assert.equal(formatResetClock(tomorrow, now, "zh"), "明天 04:05");
  assert.equal(formatResetClock(tomorrow, now, "en"), "tomorrow 04:05");
  assert.equal(formatResetClock(later, now, "zh"), "12月19日 09:00");
  assert.equal(formatResetClock(later, now, "en"), "Dec 19, 09:00");
  assert.equal(formatResetClock(now - 1000, now, "zh"), null);
  assert.equal(formatResetClock(null, now, "zh"), null);
});

test("detectSessionQuotaStop distinguishes quota exhaustion from ordinary session errors", () => {
  const now = 1_800_000_000_000;
  const resetAt = now + 2 * HOUR;
  const exhaustedUsage = {
    provider: "claudeCode",
    updatedAt: now - 30_000,
    fiveHour: { name: "5-hour", used: 100, resetsAt: resetAt },
    sevenDay: { name: "Weekly", used: 65, resetsAt: now + 3 * DAY },
  };
  const normalUsage = {
    provider: "claudeCode",
    updatedAt: now - 30_000,
    fiveHour: { name: "5-hour", used: 40, resetsAt: resetAt },
    sevenDay: null,
  };

  assert.equal(detectSessionQuotaStop({ light: "done", provider: "claudeCode", usage: exhaustedUsage, now }), null);

  const byUsage = detectSessionQuotaStop({ light: "failed", provider: "claudeCode", usage: exhaustedUsage, now });
  assert.deepEqual(byUsage, { exhausted: true, provider: "claudeCode", resetsAt: resetAt, used: 100, fromUsage: true });

  const byTranscript = detectSessionQuotaStop({
    light: "failed",
    provider: "cursor",
    usage: null,
    lastErrorText: latestTranscriptErrorText([{ role: "assistant", blocks: [{ kind: "error", message: "Rate limit exceeded" }] }]),
    now,
  });
  assert.deepEqual(byTranscript, { exhausted: true, provider: "cursor", resetsAt: null, used: null, fromUsage: false });

  const ordinaryError = detectSessionQuotaStop({
    light: "failed",
    provider: "claudeCode",
    usage: normalUsage,
    lastErrorText: "network timeout",
    lastReply: "安装失败：网络超时。",
    now,
  });
  assert.equal(ordinaryError, null);
  assert.equal(isQuotaErrorText("安装失败：网络超时。"), false);
  assert.equal(isQuotaErrorText("5-hour usage limit reached"), true);
});

test("fake desktop and demo client expose agents.usage and omit it on old desktop scenario", async () => {
  const events = { appended: () => undefined, closed: () => undefined, todos: () => undefined, clipboardCaptured: () => undefined, clipboardChanged: () => undefined };
  const normalState = createState("normal", "Fake Mac");
  const normal = createFakeHandlers(normalState, events);
  const normalAbout = await normal["desktop.about"]({}, {});
  assert.ok(normalAbout.methods.includes("agents.usage"));
  const normalUsage = await normal["agents.usage"]({}, {});
  assert.equal(normalUsage.agents.length, 2);

  normalState.usageMode = "exhausted";
  const exhaustedUsage = await normal["agents.usage"]({}, {});
  assert.equal(exhaustedUsage.agents[0].fiveHour.used, 100);
  const exhaustedSessions = await normal["agents.sessions"]({}, {});
  assert.ok(exhaustedSessions.sessions.some((item) => item.sessionId === "s-quota" && item.light === "failed"));

  normalState.usageMode = "empty";
  assert.deepEqual((await normal["agents.usage"]({}, {})).agents, []);

  const oldState = createState("old", "Old Mac");
  const old = createFakeHandlers(oldState, events);
  const oldAbout = await old["desktop.about"]({}, {});
  assert.equal(oldAbout.methods.includes("agents.usage"), false);
  await assert.rejects(() => old["agents.usage"]({}, {}), (error) => error?.code === "UNKNOWN_METHOD");

  const demo = new DemoClient({ lang: "zh" });
  const demoAbout = await demo.request("desktop.about");
  assert.ok(demoAbout.methods.includes("agents.usage"));
  const demoUsage = await demo.request("agents.usage");
  assert.ok(Array.isArray(demoUsage.agents) && demoUsage.agents.length >= 2);
  demo.close();
});
