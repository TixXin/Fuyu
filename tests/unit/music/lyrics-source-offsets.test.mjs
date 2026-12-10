import assert from "node:assert/strict";
import test from "node:test";
import {
  BROWSER_LEAD_COMPENSATION_MS,
  classifyLyricsSource,
  defaultLyricsLeadMs,
  effectiveLyricsOffsetMs,
  lyricsSourceKey,
  MAX_SOURCE_OFFSETS,
  NATIVE_LEAD_COMPENSATION_MS,
  normalizeSourceOffsets,
  setSourceOffset,
  SOURCE_OFFSETS_STORAGE_KEY,
} from "../../../src/desktop/ui/features/media/lyrics/sourceOffsets.ts";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";

test("classifyLyricsSource distinguishes browsers, native players, and Electron false positives", () => {
  for (const app of [
    "chrome.exe",
    "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
    "Microsoft.MicrosoftEdge_8wekyb3d8bbwe!MicrosoftEdge",
    "msedge.exe",
    "firefox.exe",
    "com.google.Chrome",
    "com.apple.Safari",
    "org.mozilla.firefox",
    "company.thebrowser.Browser",
    "com.brave.Browser",
    "app.zen-browser.zen",
    "QQBrowser.exe",
    "360chrome.exe",
    "Google Chrome",
  ]) {
    assert.equal(classifyLyricsSource(app), "browser", app);
  }

  for (const app of [
    "Spotify.exe",
    "cloudmusic.exe",
    "QQMusic.exe",
    "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App",
    "com.apple.Music",
    "com.spotify.client",
    "Doubao.exe",
    "C:\\Users\\me\\AppData\\Local\\Doubao\\Application\\app\\Doubao.exe",
    "C:\\Users\\me\\AppData\\Local\\Wrapper\\Application\\app\\chrome.exe",
  ]) {
    assert.equal(classifyLyricsSource(app), "native", app);
  }

  assert.equal(classifyLyricsSource(null), null);
  assert.equal(classifyLyricsSource(undefined), null);
  assert.equal(classifyLyricsSource("   "), null);
});

test("defaultLyricsLeadMs returns adaptive lead only when enabled and not locally estimated", () => {
  assert.equal(defaultLyricsLeadMs("chrome.exe", true), BROWSER_LEAD_COMPENSATION_MS);
  assert.equal(defaultLyricsLeadMs("Spotify.exe", true), NATIVE_LEAD_COMPENSATION_MS);
  assert.equal(defaultLyricsLeadMs(null, true), 0);
  assert.equal(defaultLyricsLeadMs("chrome.exe", false), 0);
  assert.equal(defaultLyricsLeadMs("Spotify.exe", false), 0);
  assert.equal(defaultLyricsLeadMs("chrome.exe", true, true), 0);
  assert.equal(defaultLyricsLeadMs("cloudmusic.exe", true, true), 0);
});

test("effectiveLyricsOffsetMs stacks global, adaptive lead, per-source, and per-song offsets", () => {
  assert.equal(
    effectiveLyricsOffsetMs({
      globalOffsetMs: 100,
      adaptiveLead: true,
      sourceApp: "chrome.exe",
      sourceOffsetMs: -500,
      songOffsetMs: 200,
    }),
    100 + BROWSER_LEAD_COMPENSATION_MS - 500 + 200,
  );
  assert.equal(
    effectiveLyricsOffsetMs({
      globalOffsetMs: 0,
      adaptiveLead: true,
      sourceApp: "cloudmusic.exe",
      estimated: true,
      sourceOffsetMs: -500,
      songOffsetMs: 0,
    }),
    -500,
  );
});

test("per-source offset storage normalizes, clamps, drops zeros, and enforces the cap", () => {
  assert.equal(SOURCE_OFFSETS_STORAGE_KEY, "fuyu-lyrics-source-offsets");
  assert.equal(lyricsSourceKey({ sourceApp: " Chrome.EXE ", activeSessionId: "x" }), "chrome.exe");
  assert.equal(lyricsSourceKey({ sourceApp: null, activeSessionId: "Spotify.exe" }), "spotify.exe");
  assert.equal(lyricsSourceKey({ sourceApp: "  ", activeSessionId: null }), null);

  let map = setSourceOffset({}, "Chrome.exe", -540);
  assert.deepEqual(map, { "chrome.exe": -500 });
  map = setSourceOffset(map, "spotify.exe", 99_999);
  assert.equal(map["spotify.exe"], 10_000);
  map = setSourceOffset(map, "chrome.exe", 0);
  assert.deepEqual(map, { "spotify.exe": 10_000 });

  const noisy = normalizeSourceOffsets({
    " Chrome.exe ": -460,
    "chrome.exe": -700,
    zero: 0,
    bad: "300",
    inf: Number.POSITIVE_INFINITY,
    "": 500,
  });
  assert.deepEqual(noisy, { "chrome.exe": -700 });

  let many = {};
  for (let i = 0; i < MAX_SOURCE_OFFSETS + 5; i += 1) {
    many = setSourceOffset(many, `app-${i}`, 500);
  }
  assert.equal(Object.keys(many).length, MAX_SOURCE_OFFSETS);
  assert.equal("app-0" in many, false);
  assert.equal(`app-${MAX_SOURCE_OFFSETS + 4}` in many, true);
});

test("lyricsAdaptiveLead defaults on in settings and respects explicit false", () => {
  assert.equal(DEFAULT_SETTINGS.lyricsAdaptiveLead, true);
  assert.equal(normalizeSettings({}).lyricsAdaptiveLead, true);
  assert.equal(normalizeSettings({ lyricsAdaptiveLead: false }).lyricsAdaptiveLead, false);
  assert.equal(normalizeSettings({ lyricsAdaptiveLead: true }).lyricsAdaptiveLead, true);
});
