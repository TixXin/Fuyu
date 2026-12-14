import assert from "node:assert/strict";
import test from "node:test";
import { clockText, leadTimer, mergeSystem, readActions, readRun, readShelf, readSystem, readTimers, readTrack, shownMs, stepLevel } from "../../../src/mobile/src/core/computerData.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { auditName } from "../../../src/mobile/src/ui/computer/auditName.ts";
import { BUILTINS, canCall, changedTarget, findSurface, levelsOf, readAudit, readCard, readSurfaces, surfaceErrorKey, titleText } from "../../../src/mobile/src/core/surfaces.ts";

const LISTED = {
  surfaces: [
    { plugin: "builtin:media", surface: "media", title: { "zh-CN": "正在播放", en: "Now playing" }, card: null, methods: [{ name: "nowPlaying", level: "read" }, { name: "playPause", level: "write" }], events: ["changed"], allowed: { read: true, write: false, control: false } },
    { plugin: "@fuyu/weather", surface: "now", title: { "zh-CN": "天气", en: "Weather" }, card: { kind: "status", value: "Shanghai 12°", caption: "Rain", icon: "cloud-rain", tone: "accent", script: "alert(1)" }, methods: [{ name: "current", level: "read" }], events: [], allowed: { read: false } },
    { plugin: 7, surface: "bad" },
    { plugin: "@ann/home", surface: "lights", title: null, card: { kind: "controls", controls: [{ kind: "slider", id: "dim", label: "Dim", method: "dim", value: 400, min: 0, max: 100 }, { kind: "video", id: "x", label: "x", method: "x" }] }, methods: [{ name: "dim", level: "control" }, { name: "odd", level: "root" }], allowed: { read: true, write: true, control: true } },
  ],
};

test("the surface list keeps only well-formed entries and plain card fields", () => {
  const surfaces = readSurfaces(LISTED);
  assert.deepEqual(surfaces.map((item) => item.plugin), ["builtin:media", "@fuyu/weather", "@ann/home"]);
  assert.deepEqual(surfaces[1].card, { kind: "status", value: "Shanghai 12°", caption: "Rain", icon: "cloud-rain", tone: "accent" });
  assert.deepEqual(surfaces[1].allowed, { read: false, write: false, control: false });
  assert.deepEqual(surfaces[2].methods, [{ name: "dim", level: "control" }]);
  assert.deepEqual(surfaces[2].card.controls, [{ kind: "slider", id: "dim", label: "Dim", method: "dim", value: 100, min: 0, max: 100, step: 10 }]);
  assert.equal(readCard({ kind: "controls", controls: [] }), null);
  assert.equal(readCard({ kind: "status" }), null);
  assert.equal(readCard({ kind: "status", value: "x", tone: "neon" }).tone, "neutral");
  assert.deepEqual(readSurfaces(null), []);
});

test("each method is allowed only at its own level", () => {
  const surfaces = readSurfaces(LISTED);
  const media = findSurface(surfaces, BUILTINS.media);
  assert.equal(canCall(media, "nowPlaying"), true);
  assert.equal(canCall(media, "playPause"), false);
  assert.equal(canCall(media, "seek"), false);
  assert.equal(canCall(undefined, "nowPlaying"), false);
  assert.deepEqual(levelsOf(media), ["read", "write"]);
  assert.deepEqual(levelsOf(surfaces[2]), ["read", "control"]);
  assert.equal(titleText(media.title, "en", "x"), "Now playing");
  assert.equal(titleText({ en: "Only" }, "zh", "x"), "Only");
  assert.equal(titleText(null, "zh", "fallback"), "fallback");
});

test("audit entries, errors and pushed changes read safely", () => {
  assert.deepEqual(readAudit({ entries: [{ at: 5, device: "iPhone", plugin: "builtin:system", level: "control", method: "setVolume", outcome: "denied" }, { plugin: "x", level: "root", method: "m" }] }), [{ at: 5, device: "iPhone", plugin: "builtin:system", level: "control", method: "setVolume", outcome: "denied" }]);
  assert.equal(surfaceErrorKey("NOT_GRANTED"), "surfaceNotGranted");
  assert.equal(surfaceErrorKey("SYSTEM_NOT_GRANTED"), "surfaceSystemOff");
  assert.equal(surfaceErrorKey("RATE_LIMITED"), "surfaceBusy");
  assert.equal(surfaceErrorKey("METHOD_NOT_FOUND"), "surfaceOld");
  assert.equal(surfaceErrorKey("WHATEVER"), "surfaceFailed");
  assert.deepEqual(changedTarget({ plugin: "builtin:media", surface: "media", event: "changed", data: 1 }), { plugin: "builtin:media", surface: "media", event: "changed", data: 1 });
  assert.equal(changedTarget({ list: true }), null);
  const t = (key) => zh[key];
  const entry = (plugin, method) => ({ at: 1, device: "iPhone", plugin, level: "control", method, outcome: "succeeded" });
  assert.equal(auditName(entry("builtin:system", "setVolume"), t), "声音与屏幕 · 调音量");
  assert.equal(auditName(entry("builtin:clipboard", "copyText"), t), "剪贴板 · 复制到电脑");
  assert.equal(auditName(entry("builtin:clipboard", "pasteText"), t), "剪贴板 · 粘到光标处");
  assert.equal(auditName(entry("builtin:file-shelf", "put"), t), "文件中转 · 发文件到电脑");
  assert.equal(auditName(entry("builtin:system", "futureAction"), t), "声音与屏幕 · 其他操作");
  assert.equal(auditName(entry("@ann/home", "dim"), t, new Map([["@ann/home", "家"]])), "家 · 其他操作", "a third-party entry hides raw method names");
  assert.equal(auditName(entry("@ann/home", "run"), t), "@ann/home · 其他操作", "built-in labels never dress up a third-party method");
});

test("built-in data turns into what the tiles show", () => {
  assert.equal(readTrack({ available: true, playing: true, title: "Song", canNext: true }).title, "Song");
  assert.equal(readTrack("x"), null);
  const system = readSystem({ levels: { volume: 30, muted: false, brightness: 140, brightnessSettable: true }, keepAwake: { manualActive: true } });
  assert.deepEqual(system, { volume: 30, muted: false, brightness: 100, brightnessSettable: true, keepAwake: true });
  assert.deepEqual(mergeSystem(system, { volume: 40, muted: true, brightness: 50, brightnessSettable: true }), { volume: 40, muted: true, brightness: 50, brightnessSettable: true, keepAwake: true }, "a levels-only answer keeps keep-awake");
  assert.equal(stepLevel(35, 10), 50);
  assert.equal(stepLevel(95, 10), 100);
  assert.equal(stepLevel(null, -10), 40);
  const timers = readTimers({ timers: [{ id: "a", kind: "countdown", durationMs: 60_000, elapsedMs: 10_000, runningSince: 1000, alerted: false }, { id: "b", kind: "stopwatch", elapsedMs: 0, runningSince: null }, { id: 3 }] });
  assert.deepEqual(timers.map((timer) => timer.id), ["a", "b"]);
  assert.equal(shownMs(timers[0], 11_000), 40_000);
  assert.equal(clockText(40_000), "00:40");
  assert.equal(clockText(3_723_000), "1:02:03");
  assert.equal(leadTimer(timers).id, "a");
  assert.equal(leadTimer([{ ...timers[1] }, { ...timers[0], runningSince: null, alerted: true }]).id, "a", "a ringing timer comes first");
  assert.equal(leadTimer([]), null);
  assert.deepEqual(readShelf({ items: [{ id: "f", name: "a.pdf", size: 3, path: "/secret" }] }), [{ id: "f", name: "a.pdf", isDir: false, size: 3, missing: false }]);
  assert.deepEqual(readActions({ actions: [{ id: "x", title: { en: "Leave" }, risk: "low" }, { title: "no id" }] }), [{ id: "x", title: { en: "Leave" }, risk: "low" }]);
  assert.deepEqual(readRun({ state: "needs-confirm", output: null, error: null }), { state: "needs-confirm", output: null, error: null });
  assert.deepEqual(readRun(null), { state: "failed", output: null, error: null });
});
