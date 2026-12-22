import assert from "node:assert/strict";
import test from "node:test";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults.ts";
import { trayAgents } from "../../../src/desktop/ui/features/agent-status/plugin/trayCard.ts";
import { nextMeeting } from "../../../src/desktop/ui/features/calendar/plugin/trayCard.ts";
import { trayMedia } from "../../../src/desktop/ui/features/media/plugin/trayCard.ts";
import { islandMenuLight, meetingStartsIn } from "../../../src/desktop/ui/windows/tray-menu/trayCard.ts";
import { normalizeTrayMenuLayout } from "../../../src/desktop/ui/windows/tray-menu/storage.ts";
import { cardActionTarget, cardCommandId, cardIsEmpty, parseTrayPluginCards, shownTrayCards, toggleTrayPluginCard, trayCardView } from "../../../src/desktop/ui/windows/tray-menu/pluginCards.ts";
import { entryShown, shownFeatures, shownStatus } from "../../../src/desktop/ui/windows/tray-menu/builtinEntries.ts";

const NOW = Date.UTC(2026, 10, 15, 7, 0);
const event = (uid, startMin, endMin, extra = {}) => ({
  uid, title: uid, startMs: NOW + startMin * 60_000, endMs: NOW + endMin * 60_000, allDay: false, location: null, meetingLink: null, calendar: "c", ...extra,
});

test("the tray card layout falls back to the shortcuts layout", () => {
  assert.equal(normalizeTrayMenuLayout("status"), "status");
  assert.equal(normalizeTrayMenuLayout("compact"), "compact");
  assert.equal(normalizeTrayMenuLayout(null), "entry");
  assert.equal(normalizeTrayMenuLayout("\"status\""), "entry");
});

test("the next meeting skips all-day and finished events and looks 12 hours ahead", () => {
  const events = [event("over", -60, -5), event("allday", -60, 600, { allDay: true }), event("later", 90, 120), event("soon", 25, 55), event("far", 800, 860)];
  assert.equal(nextMeeting(events, NOW)?.title, "soon");
  assert.equal(nextMeeting([event("now", -10, 20)], NOW)?.title, "now");
  assert.equal(nextMeeting([event("far", 800, 860)], NOW), null);
});

test("meeting start reads as now, minutes or hours", () => {
  assert.deepEqual(meetingStartsIn({ startMs: NOW - 1, endMs: NOW }, NOW), { kind: "now" });
  assert.deepEqual(meetingStartsIn({ startMs: NOW + 24.5 * 60_000, endMs: NOW }, NOW), { kind: "minutes", value: 25 });
  assert.deepEqual(meetingStartsIn({ startMs: NOW + 150 * 60_000, endMs: NOW }, NOW), { kind: "hours", value: 3 });
});

test("agents count working sessions and ones waiting for you, not closed ones or subagents", () => {
  const base = { provider: "claudeCode", cwd: null, title: null, model: null, effort: null, lastMessage: null, updatedAt: 0, host: null, turnStartedAt: null };
  const sessions = [
    { ...base, sessionId: "a", phase: "running" },
    { ...base, sessionId: "b", phase: "waiting" },
    { ...base, sessionId: "c", phase: "running", closed: true },
    { ...base, sessionId: "d", phase: "running", parentId: "a" },
    { ...base, sessionId: "e", phase: "completed" },
  ];
  assert.deepEqual(trayAgents(sessions), { running: 1, waiting: 1 });
  assert.equal(trayAgents([]), null);
});

test("media shows only when something is loaded", () => {
  const media = { available: true, playbackStatus: "paused", title: "Song", artist: null, sourceApp: "App", thumbnail: null, positionMs: 50, durationMs: 100, canNext: false };
  assert.deepEqual(trayMedia(media), { title: "Song", artist: null, source: "App", thumbnail: null, playing: false, progress: 0.5, canNext: false, canPlayPause: true });
  assert.equal(trayMedia({ ...media, canPlayPause: false }).canPlayPause, false);
  assert.equal(trayMedia({ ...media, playbackStatus: "unavailable" }), null);
  assert.equal(trayMedia({ ...media, title: null }), null);
});

test("tray card page names map onto island pages and nothing else gets through", async () => {
  const { trayMenuIslandPage } = await import("../../../src/desktop/ui/windows/island/trayMenuPage.ts");
  const { pageSlot } = await import("../../../src/desktop/ui/windows/island/slots/pageSlot.ts");
  assert.equal(trayMenuIslandPage("file-shelf"), "shelf");
  assert.equal(trayMenuIslandPage("agent"), "agents");
  assert.equal(trayMenuIslandPage("notes"), "todo");
  assert.equal(trayMenuIslandPage("settings"), null);
  assert.equal(trayMenuIslandPage("toString"), null);
  assert.equal(trayMenuIslandPage(3), null);
  const removeCustom = pageSlot.add({
    id: "@fuyu/weather:forecast",
    label: "Forecast",
    icon: () => null,
    component: () => null,
  }, "@fuyu/weather", { external: true });
  try {
    assert.equal(trayMenuIslandPage("@fuyu/weather:forecast"), "@fuyu/weather:forecast");
  } finally {
    removeCustom();
  }
  assert.equal(trayMenuIslandPage("@fuyu/weather:forecast"), null);
});

test("tray card entries follow the built-in plugin switches", () => {
  const off = new Set(["translation", "todos", "music"]);
  assert.equal(entryShown(off, "translate"), false);
  assert.equal(entryShown(off, "notes"), false);
  assert.equal(entryShown(off, "file-shelf"), true);
  assert.deepEqual(shownFeatures(off, ["screenshot", "translate", "clipboard"]), ["screenshot", "clipboard"]);
  const status = shownStatus({ media: { title: "x" }, meeting: { title: "m" }, agents: { total: 1 }, now: 1 }, off);
  assert.equal(status.media, null);
  assert.deepEqual(status.meeting, { title: "m" });
  assert.equal(status.now, 1);
});

test("island menu tone follows the collapsed island rather than the system alone", () => {
  const base = { ...DEFAULT_SETTINGS, islandForm: "top" };
  assert.equal(islandMenuLight(base, false), false);
  assert.equal(islandMenuLight({ ...base, themeMode: "light" }, true), true);
  assert.equal(islandMenuLight({ ...base, themeMode: "system" }, false), true);
  assert.equal(islandMenuLight({ ...base, themeMode: "system" }, true), false);
  assert.equal(islandMenuLight({ ...base, themeMode: "light", collapsedDark: true }, false), false);
  assert.equal(islandMenuLight({ ...base, themeMode: "system", collapsedDark: true }, false), false);
  assert.equal(islandMenuLight({ ...base, themeMode: "light", islandForm: "notch" }, false), false);
  assert.equal(islandMenuLight({ ...base, themeMode: "light", islandForm: "auto" }, false, true), false);
  assert.equal(islandMenuLight({ ...base, themeMode: "light", lightBackgroundColor: "#141418" }, false), false);
});

const status = (plugin, value = "1") => ({ plugin, name: plugin, card: { kind: "status", title: null, value, caption: null, tone: null } });

test("plugin cards are off until the user turns them on, and a broken switch list means none", () => {
  assert.deepEqual(parseTrayPluginCards(null), []);
  assert.deepEqual(parseTrayPluginCards("not json"), []);
  assert.deepEqual(parseTrayPluginCards('{"a":1}'), []);
  assert.deepEqual(parseTrayPluginCards('["@ann/a","",3,"@ann/a","@ann/b"]'), ["@ann/a", "@ann/b"]);
  assert.deepEqual(shownTrayCards([status("@ann/a")], []), []);
});

test("shown plugin cards follow the order they were turned on and skip cards that are gone or empty", () => {
  const cards = [status("@ann/a"), status("@ann/b"), { plugin: "@ann/c", name: "c", card: { kind: "list", title: null, items: [] } }];
  assert.deepEqual(shownTrayCards(cards, ["@ann/b", "@ann/gone", "@ann/c", "@ann/a"]).map((card) => card.plugin), ["@ann/b", "@ann/a"]);
  assert.equal(cardIsEmpty(cards[2].card), true);
  assert.equal(cardIsEmpty({ kind: "controls", title: null, controls: [] }), true);
  assert.equal(cardIsEmpty(cards[0].card), false);
});

test("turning a plugin card on puts it last and turning it off takes it out", () => {
  assert.deepEqual(toggleTrayPluginCard(["@ann/a"], "@ann/b", true), ["@ann/a", "@ann/b"]);
  assert.deepEqual(toggleTrayPluginCard(["@ann/a", "@ann/b"], "@ann/a", true), ["@ann/b", "@ann/a"]);
  assert.deepEqual(toggleTrayPluginCard(["@ann/a", "@ann/b"], "@ann/a", false), ["@ann/b"]);
});

test("a card button runs the command through the same id the tray commands use", () => {
  assert.equal(cardCommandId("@ann/pomodoro", "start"), "@ann/pomodoro\nstart");
  assert.equal(cardActionTarget("@ann/pomodoro", "ctrl:start"), "@ann/pomodoro\nctrl:start");
});

test("tray cards normalize both fuyu-view/v1 and legacy shapes onto fuyu-view/v1", () => {
  const legacyDoc = trayCardView(status("@ann/a", "42"), "en");
  assert.equal(legacyDoc.protocol, "fuyu-view/v1");
  assert.equal(legacyDoc.block.type, "metric");
  assert.equal(legacyDoc.block.value, "42");

  const v1Card = {
    plugin: "@ann/v1",
    name: "V1",
    card: { kind: "status", title: null, value: "", caption: null, tone: null },
    view: {
      protocol: "fuyu-view/v1",
      title: { "zh-CN": "状态", en: "Status" },
      block: {
        type: "metric",
        value: "99%",
        label: "CPU",
        tone: "info",
        progress: 0.99,
      },
    },
  };
  assert.equal(cardIsEmpty(v1Card.card, v1Card.view), false);
  const adapted = trayCardView(v1Card, "en");
  assert.equal(adapted.block.type, "metric");
  assert.equal(adapted.block.tone, "info");
});
