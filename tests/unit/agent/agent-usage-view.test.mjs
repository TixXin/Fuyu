import assert from "node:assert/strict";
import test from "node:test";
import { availableLines, creditEditions, EMPTY_USAGES, expiredLines, formatCredit, rulerSpots, shownUsage, usageLines, usageWindows } from "../../../src/desktop/ui/features/agent-status/usage.ts";
import { creditRingActive, creditRingColor, creditRingSpec, ringArcColor, ringArcSpecs, ringExtraCount, ringGeometry } from "../../../src/desktop/ui/features/agent-status/usageRings.ts";
import { emptyTide, normalizeTide, recordTide, tideArea, tideDayKey, tideMinutes, tideSlot } from "../../../src/desktop/ui/features/agent-status/tide.ts";

const window = (name, used, resetsAt = null) => ({ name, used, resetsAt });
const usage = { updatedAt: 0, fiveHour: window("5h", 42), sevenDay: window("7d", 16), models: [window("Opus", 63)], plan: null };

test("settings saved before the usage options keep showing every window and the sleeping jellyfish", async () => {
  const { normalizeSettings, DEFAULT_SETTINGS } = await import("../../../src/desktop/ui/lib/settings/settings.ts");
  const old = normalizeSettings({ agentShowUsage: true });
  assert.deepEqual(old.agentUsageHidden, []);
  assert.equal(old.agentUsageTightest, false);
  assert.equal(old.agentUsageReset, "tightest");
  assert.equal(old.agentUsageStyle, "number");
  assert.equal(old.agentUsageShow, "used");
  assert.equal(old.agentEmptyStyle, "sleep");
  assert.equal(DEFAULT_SETTINGS.agentEmptyStyle, "sleep");
  assert.deepEqual(normalizeSettings({ agentUsageHidden: ["codex", "bogus", 3, "codex", "models"] }).agentUsageHidden, ["codex", "models"]);
  assert.deepEqual(normalizeSettings({ agentUsageHidden: "codex" }).agentUsageHidden, []);
  assert.deepEqual(normalizeSettings({ agentUsageHidden: ["cursor", "dsh", "grok"] }).agentUsageHidden, ["cursor", "dsh"], "only sources that have usage can be hidden");
  assert.equal(normalizeSettings({ agentEmptyStyle: "rainbow" }).agentEmptyStyle, "sleep");
  assert.equal(normalizeSettings({ agentUsageStyle: "ring" }).agentUsageStyle, "ring");
  assert.equal(normalizeSettings({ agentUsageShow: "remaining" }).agentUsageShow, "remaining");
  assert.equal(normalizeSettings({ agentUsageShow: "bogus" }).agentUsageShow, "used");
  assert.equal(old.agentUsageLayout, "chips", "settings saved before the layouts open on the one-row chips");
  assert.equal(old.agentUsageRingStyle, "hoverExpand", "compact rings default to hover-expand");
  assert.equal(normalizeSettings({ agentUsageLayout: "strip" }).agentUsageLayout, "strip");
  assert.equal(normalizeSettings({ agentUsageLayout: "rings" }).agentUsageLayout, "rings");
  assert.equal(normalizeSettings({ agentUsageLayout: "ruler" }).agentUsageLayout, "ruler");
  assert.equal(normalizeSettings({ agentUsageLayout: "grid" }).agentUsageLayout, "chips");
  assert.equal(normalizeSettings({ agentUsageRingStyle: "dualArc" }).agentUsageRingStyle, "dualArc");
  assert.equal(normalizeSettings({ agentUsageRingStyle: "multiArc" }).agentUsageRingStyle, "multiArc");
  assert.equal(normalizeSettings({ agentUsageRingStyle: "concentric" }).agentUsageRingStyle, "concentric");
  assert.equal(normalizeSettings({ agentUsageRingStyle: "withNumber" }).agentUsageRingStyle, "withNumber");
  assert.equal(normalizeSettings({ agentUsageRingStyle: "dockTray" }).agentUsageRingStyle, "dockTray");
  assert.equal(normalizeSettings({ agentUsageRingStyle: "unknown" }).agentUsageRingStyle, "hoverExpand");
});

test("compact ring geometry splits arcs by style and highlights tight limits", () => {
  assert.deepEqual(ringArcSpecs([], "dualArc"), []);
  const single = ringArcSpecs([1], "dualArc");
  assert.equal(single.length, 1);
  assert.equal(single[0].kind, "circle");
  assert.equal(single[0].dash, 3.5, "tiny non-zero usage stays visible as a short tick");

  const dual = ringArcSpecs([42, 99, 12], "dualArc");
  assert.equal(dual.length, 2);
  assert.ok(dual.every((spec) => spec.kind === "path"));
  assert.equal(ringExtraCount(3, "dualArc"), 1);
  assert.equal(ringExtraCount(3, "dockTray"), 1);
  assert.equal(ringExtraCount(3, "hoverExpand"), 0);

  const multi = ringArcSpecs([100, 72, 34], "multiArc");
  assert.equal(multi.length, 3);
  assert.ok(multi.every((spec) => spec.kind === "path"));
  assert.equal(ringExtraCount(3, "multiArc"), 0);

  const concentric = ringArcSpecs([20, 88, 55], "concentric");
  assert.equal(concentric.length, 2);
  assert.equal(concentric[0].kind, "circle");
  assert.equal(concentric[1].kind, "circle");
  assert.equal(concentric[0].used, 88, "outer concentric ring carries the tightest window");
  assert.equal(concentric[1].used, 55, "inner concentric ring carries the second tightest window");
  assert.ok(concentric[1].r < concentric[0].r, "inner ring sits inside the outer ring");
  assert.equal(ringGeometry("concentric").iconSize, 13);

  const remainingRing = ringArcSpecs([27, 80], "dualArc", true);
  assert.equal(remainingRing[0].dash, 73);
  assert.equal(remainingRing[0].used, 27);
  assert.equal(remainingRing[1].dash, 20);
  assert.equal(remainingRing[1].used, 80);

  assert.equal(ringArcColor("claudeCode", 42), "var(--usage-ring-claudeCode, var(--color-accent))");
  assert.equal(ringArcColor("claudeCode", 85), "var(--color-warning)");
  assert.equal(ringArcColor("claudeCode", 96), "var(--error-text, var(--color-light-needs))");

  assert.equal(creditRingActive({ kind: "credits", today: 0, sevenDay: 0 }), false);
  assert.equal(creditRingActive({ kind: "credits", today: 0, sevenDay: 40 }), true);
  assert.equal(creditRingActive({ kind: "balance", currency: "CNY", total: "0.00" }), false);
  assert.equal(creditRingActive({ kind: "balance", currency: "CNY", total: "55.30" }), true);
  assert.equal(creditRingSpec({ kind: "balance", currency: "CNY", total: "55.30" }, "hoverExpand").dash, 100);
  assert.equal(creditRingSpec({ kind: "credits", today: 0, sevenDay: 0 }, "hoverExpand").dash, 0);
  assert.equal(creditRingColor("dsh"), "var(--usage-ring-dsh, var(--color-accent))");
});

test("ruler markers never sit on top of each other and stay on the scale", () => {
  assert.deepEqual(rulerSpots([]), []);
  assert.deepEqual(rulerSpots([10, 60]), [10, 60]);
  const close = rulerSpots([40, 41, 42]);
  assert.ok(close[1] - close[0] >= 13 && close[2] - close[1] >= 13, `markers spread apart: ${close}`);
  const crowdedTop = rulerSpots([99, 100, 100]);
  assert.ok(crowdedTop.every((spot) => spot >= 0 && spot <= 100), `markers stay on the scale: ${crowdedTop}`);
  assert.ok(crowdedTop[1] - crowdedTop[0] >= 13 && crowdedTop[2] - crowdedTop[1] >= 13, `markers near 100 spread to the left: ${crowdedTop}`);
  const reordered = rulerSpots([80, 20]);
  assert.ok(reordered[0] > reordered[1], "each marker keeps its own value's place");
});

test("an agent whose every window is past its reset shows as expired instead of vanishing", () => {
  const readAt = 10_000_000;
  const old = { updatedAt: 1_000, fiveHour: window("5h", 40, 2_000), sevenDay: window("7d", 60, 3_000), models: [], plan: null, source: "hud" };
  const usages = { claude: old, codex: { ...old, updatedAt: readAt - 60_000, sevenDay: window("7d", 20, readAt + 60_000) }, others: {}, credits: {}, readAt };
  assert.deepEqual(availableLines(usages).map((line) => line.source), ["codex"], "the expired one has no live line");
  assert.deepEqual(expiredLines(usages, { hidden: [] }).map((line) => [line.source, line.updatedAt]), [["claudeCode", 1_000]]);
  assert.deepEqual(expiredLines(usages, { hidden: ["claudeCode"] }), [], "a hidden agent stays hidden");
  assert.deepEqual(expiredLines(usages, { hidden: [], agentsOff: ["claudeCode"] }), [], "an agent turned off stays off");

  const agOffline = { ...EMPTY_USAGES, readAt, others: { antigravity: { updatedAt: null, fiveHour: null, sevenDay: null, models: [], plan: null, source: "antigravity", error: { kind: "tokenExpired", message: "expired" } } } };
  assert.deepEqual(expiredLines(agOffline, { hidden: [] }).map((line) => [line.source, line.updatedAt]), [["antigravity", null]]);
  assert.deepEqual(expiredLines(agOffline, { hidden: ["antigravity"] }), []);
  assert.deepEqual(expiredLines(agOffline, { hidden: [], agentsOff: ["antigravity"] }), []);
  const agNotInstalled = { ...EMPTY_USAGES, readAt, others: { antigravity: { updatedAt: null, fiveHour: null, sevenDay: null, models: [], plan: null, source: "antigravity", error: { kind: "noCredentials", message: "none" } } } };
  assert.deepEqual(expiredLines(agNotInstalled, { hidden: [] }), [], "noCredentials stays hidden for users without Antigravity");
});

test("credits read without long decimals and raw window names get readable labels", () => {
  assert.equal(formatCredit(1240), "1,240");
  assert.equal(formatCredit(31.416), "31.42");
  assert.equal(formatCredit(8930.1234), "8,930", "big balances drop the decimals so they fit a tile");
  assert.equal(formatCredit(0), "0");
  const cursor = { updatedAt: 0, fiveHour: null, sevenDay: null, models: [window("month", 12), window("cursorAuto", 30), window("Opus", 5)], plan: null };
  const labels = usageWindows(cursor, { fiveHour: "5h", sevenDay: "7d", names: { month: "This month", cursorAuto: "Auto" } }).map((cell) => cell.label);
  assert.deepEqual(labels, ["This month", "Auto", "Opus"]);
});

test("hidden windows drop out and 'tightest' keeps only the fullest of what is left", () => {
  const view = (hidden, tightest = false) => shownUsage(usage, { hidden, tightest });
  assert.deepEqual(view([]), usage);
  const noModels = view(["models"]);
  assert.deepEqual([noModels.fiveHour?.name, noModels.sevenDay?.name, noModels.models.length], ["5h", "7d", 0]);
  const tight = view([], true);
  assert.deepEqual([tight.fiveHour?.name, tight.sevenDay, tight.models.length], ["5h", null, 0]);
  const tightModelsOnly = view(["fiveHour", "sevenDay"], true);
  assert.deepEqual([tightModelsOnly.fiveHour, tightModelsOnly.sevenDay, tightModelsOnly.models.map((model) => model.name)], [null, null, ["Opus"]]);
  const tightNoModels = view(["models"], true);
  assert.deepEqual([tightNoModels.fiveHour?.name, tightNoModels.sevenDay], ["5h", null]);
  const nothing = view(["fiveHour", "sevenDay", "models"], true);
  assert.deepEqual([nothing.fiveHour, nothing.sevenDay, nothing.models], [null, null, []]);
});

test("every source this computer can read gets a line, in a fixed order, and credits read as figures", () => {
  const credit = (fields) => ({ provider: "workbuddy", updatedAt: 0, source: null, available: true, credits: null, wallets: [], error: null, ...fields });
  const usages = {
    ...EMPTY_USAGES,
    codex: usage,
    others: { cursor: { ...usage, fiveHour: null, sevenDay: null }, glm: { ...usage, fiveHour: null, sevenDay: null, models: [] }, antigravity: usage },
    credits: {
      dsh: credit({ provider: "dsh", wallets: [{ currency: "CNY", total: "32.10", toppedUp: "30", granted: "2.10" }] }),
      workbuddy: credit({ credits: { today: 5, sevenDay: 40, total: 90, totalTokens: 0, sessions: 1 } }),
    },
  };
  const lines = availableLines(usages);
  assert.deepEqual(lines.map((line) => line.source), ["codex", "antigravity", "cursor", "workbuddy", "dsh"], "a plan with no numbers has no line");
  assert.deepEqual(lines[3].credit, { kind: "credits", today: 5, sevenDay: 40 });
  assert.deepEqual(creditEditions(lines[3].credit), ["cn", "ai"], "when the edition is unknown both sites are offered");
  const global = credit({ credits: { today: 5, sevenDay: 40, total: 90, totalTokens: 0, sessions: 1 }, editions: ["ai"] });
  assert.deepEqual(creditEditions(availableLines({ ...EMPTY_USAGES, credits: { workbuddy: global } })[0].credit), ["ai"]);
  assert.deepEqual(lines[4].credit, { kind: "balance", currency: "CNY", total: "32.10" });
  const longWallet = credit({ provider: "dsh", wallets: [{ currency: "CNY", total: "56.8285536000000000", toppedUp: "56.8285536000000000", granted: "0.00" }] });
  assert.deepEqual(availableLines({ ...EMPTY_USAGES, credits: { dsh: longWallet } }).at(-1).credit, { kind: "balance", currency: "CNY", total: "56.82" }, "a balance with many decimals is cut to cents, not rounded up");
  assert.equal(availableLines({ ...usages, credits: { workbuddy: credit({}) } }).some((line) => line.source === "workbuddy"), false, "no credits and no wallet means no line");
  const view = { hidden: ["cursor", "fiveHour"], tightest: false, reset: "tightest", style: "number", agentsOff: ["antigravity", "dsh"] };
  const shown = usageLines(usages, view);
  assert.deepEqual(shown.map((line) => line.source), ["codex", "workbuddy"], "agents turned off and sources hidden here both drop out");
  assert.equal(shown[0].usage.fiveHour, null);
  assert.deepEqual(usageLines(usages, { ...view, hidden: ["fiveHour", "sevenDay"], agentsOff: [] }).map((line) => line.source), ["codex", "antigravity", "cursor", "workbuddy", "dsh"], "lines with only per-model windows stay");
  assert.deepEqual(usageLines(usages, { ...view, hidden: ["models"], agentsOff: [] }).map((line) => line.source), ["codex", "antigravity", "workbuddy", "dsh"], "a line left with no window drops out");
  const sub2apiWallet = credit({ provider: "sub2api", wallets: [{ currency: "USD", total: "18.75", toppedUp: "18.75", granted: "0.00" }] });
  const withSub2Api = availableLines({ ...EMPTY_USAGES, credits: { sub2api: sub2apiWallet } });
  assert.deepEqual(withSub2Api, [{ source: "sub2api", credit: { kind: "balance", currency: "USD", total: "18.75" } }]);
});

const at = (hours, minutes) => new Date(2026, 10, 23, hours, minutes).getTime();
const session = (provider, sessionId, phase = "running") => ({ provider, sessionId, phase, updatedAt: 0 });

test("the tide counts running sessions per quarter hour and starts over the next day", () => {
  const nine = at(9, 20);
  const day = tideDayKey(nine);
  const first = recordTide(emptyTide(day), [session("claudeCode", "a"), session("claudeCode", "b"), session("codex", "c", "completed"), session("cursor", "d")], nine);
  const slot = tideSlot(nine);
  assert.equal(slot, 37);
  assert.equal(first.slots.claude[slot], 2);
  assert.equal(first.slots.codex[slot], 0);
  assert.equal(first.slots.other[slot], 1);
  assert.deepEqual(first.sessions, { claude: ["a", "b"], codex: [], other: ["d"] });
  assert.equal(first.lastActiveAt, nine);
  assert.equal(tideMinutes(first, "claude"), 15);

  assert.equal(recordTide(first, [session("claudeCode", "a")], nine + 1000), first, "nothing new within the same minute must not rewrite storage");
  assert.equal(recordTide(first, [], at(10, 0)), first);

  const later = recordTide(first, [session("claudeCode", "a")], at(9, 50));
  assert.equal(later.slots.claude[slot], 2);
  assert.equal(later.slots.claude[tideSlot(at(9, 50))], 1);
  assert.deepEqual(later.sessions.claude, ["a", "b"]);

  const tomorrow = recordTide(later, [session("codex", "e")], new Date(2026, 10, 24, 0, 5).getTime());
  assert.equal(tomorrow.day, "2026-11-24");
  assert.deepEqual(tomorrow.sessions, { claude: [], codex: ["e"], other: [] });
  assert.equal(tomorrow.slots.claude.some((count) => count > 0), false);
});

test("a saved tide from another day or in a broken shape reads as an empty day", () => {
  const today = "2026-11-23";
  assert.deepEqual(normalizeTide(null, today), emptyTide(today));
  assert.deepEqual(normalizeTide({ ...emptyTide("2026-11-22"), lastActiveAt: 5 }, today), emptyTide(today));
  const broken = normalizeTide({ day: today, slots: { claude: [1, -2, "x", 2.6] }, sessions: { codex: ["a", "a", 7] }, lastActiveAt: "soon" }, today);
  assert.equal(broken.slots.claude.length, 96);
  assert.deepEqual(broken.slots.claude.slice(0, 4), [1, 0, 0, 3]);
  assert.deepEqual(broken.sessions, { claude: [], codex: ["a"], other: [] });
  assert.equal(broken.lastActiveAt, null);
});

test("the tide wave is flat where nothing ran and closes back on the baseline", () => {
  assert.equal(tideArea(Array(96).fill(0), 640, 60, 50), null);
  const counts = Array(96).fill(0);
  counts[40] = 3;
  const path = tideArea(counts, 640, 60, 50);
  assert.match(path, /^M0 60/);
  assert.match(path, /640 60Z$/);
  assert.match(path, / 10\b/);
});
