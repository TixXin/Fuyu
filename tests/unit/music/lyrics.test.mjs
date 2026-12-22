import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import { karaokeWords, lineIndexAt, longestLyric, lyricAt, parseLrc, playbackPosition, trackKey, wordFill } from "../../../src/desktop/ui/features/media/lyrics/lrc.ts";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { suggestsChineseSources } from "../../../src/desktop/ui/features/media/lyrics/chineseHint.ts";

test("LRC lines are parsed, sorted and shifted by the offset tag", () => {
  const lines = parseLrc(
    "[ti:晴天]\n[ar:周杰伦]\n[offset:+500]\n[00:20.50]故事的小黄花\n[00:10.5][01:00.123]副歌\n[00:30.00]\n纯文本行",
  );
  assert.deepEqual(lines, [
    { timeMs: 10_000, text: "副歌" },
    { timeMs: 20_000, text: "故事的小黄花" },
    { timeMs: 29_500, text: "" },
    { timeMs: 59_623, text: "副歌" },
  ]);
  assert.deepEqual(parseLrc("\uFEFF[00:01.00]a\r\n[00:02.00]b").map((line) => line.text), ["a", "b"]);
  assert.deepEqual(parseLrc("no tags at all"), []);
});

test("the line being sung is the last one that started", () => {
  const lines = parseLrc("[00:01.00]a\n[00:02.00]b\n[00:03.00]c");
  assert.equal(lineIndexAt(lines, 500), -1);
  assert.equal(lineIndexAt(lines, 1000), 0);
  assert.equal(lineIndexAt(lines, 2999), 1);
  assert.equal(lineIndexAt(lines, 99_000), 2);
  assert.equal(lineIndexAt([], 1000), -1);
});

test("the position moves on from Windows' reading only while playing", () => {
  const state = { positionMs: 10_000, durationMs: 11_000, updatedAt: 1000, playbackStatus: "playing" };
  assert.equal(playbackPosition(state, 1500), 10_500);
  assert.equal(playbackPosition(state, 9000), 11_000);
  assert.equal(playbackPosition({ ...state, playbackStatus: "paused" }, 9000), 10_000);
});

test("a track is looked up once, whatever small differences in its reported length", () => {
  assert.equal(trackKey({ title: "晴天", artist: "周杰伦", durationMs: 269_000 }), trackKey({ title: "晴天", artist: "周杰伦", durationMs: 269_400 }));
  assert.equal(trackKey({ title: null, artist: null, durationMs: 0 }), null);
});

test("lyrics settings start offline and keep the offset in range", () => {
  const settings = normalizeSettings({});
  assert.equal(settings.lyricsOnline, false);
  assert.equal(settings.lyricsFolder, "");
  assert.equal(settings.lyricsOnIsland, false);
  assert.equal(settings.lyricsIslandCenter, false);
  assert.equal(normalizeSettings({ lyricsOnIsland: true }).lyricsOnIsland, true);
  assert.equal(normalizeSettings({ lyricsIslandCenter: true }).lyricsIslandCenter, true);
  assert.equal(normalizeSettings({ lyricsOffsetMs: 9000 }).lyricsOffsetMs, 3000);
  assert.equal(normalizeSettings({ lyricsOffsetMs: -1234 }).lyricsOffsetMs, -1200);
  assert.equal(normalizeSettings({ lyricsFolder: " D:\\Lyrics " }).lyricsFolder, "D:\\Lyrics");
});

test("enhanced LRC word times become the line's words", () => {
  const parse = parseLrc;
  const [line] = parse("[00:17.51]<00:17.51>Oh <00:17.80>I <00:18.21>believe<00:19.75>");
  assert.equal(line.text, "Oh I believe");
  assert.deepEqual(line.words, [
    { startMs: 17_510, endMs: 17_800, text: "Oh " },
    { startMs: 17_800, endMs: 18_210, text: "I " },
    { startMs: 18_210, endMs: 19_750, text: "believe" },
  ]);
  assert.deepEqual(parse("[00:01.00]啊 <00:01.50>哦<00:02.00>")[0].words?.map((word) => [word.startMs, word.text]), [[1000, "啊 "], [1500, "哦"]]);
  assert.equal(parse("[00:01.00]plain")[0].words, undefined);
  assert.equal(parse("[00:01.00]<00:01.00><00:02.00>")[0].words, undefined);
  const repeated = parse("[offset:+100]\n[00:01.00][00:10.00]<00:01.00>a<00:01.50>b<00:02.00>");
  assert.deepEqual(repeated.map((l) => l.words?.map((word) => word.startMs)), [[900, 1400], [9900, 10_400]]);
  assert.equal(parse("[00:01.00]a <b> c")[0].text, "a <b> c");
  assert.deepEqual(wordFill({ startMs: 1000, endMs: 1400, text: "x" }, 1100), { delayMs: -100, durationMs: 400 });
  assert.deepEqual(wordFill({ startMs: 2000, endMs: 2000, text: "x" }, 1000), { delayMs: 1000, durationMs: 1 });
});

test("a Chinese song with no lyrics from LRCLIB suggests Kugou and NetEase", () => {
  const song = { title: "不找了", artist: "隔壁老樊" };
  const lrclibOnly = { lyricsOnline: true, lyricsChinese: false };
  assert.equal(suggestsChineseSources(song, lrclibOnly, true), true);
  assert.equal(suggestsChineseSources(song, lrclibOnly, false), false);
  assert.equal(suggestsChineseSources(song, { lyricsOnline: true, lyricsChinese: true }, true), false);
  assert.equal(suggestsChineseSources(song, { lyricsOnline: false }, true), false);
  assert.equal(suggestsChineseSources({ title: "Yesterday", artist: "The Beatles" }, lrclibOnly, true), false);
  assert.equal(suggestsChineseSources({ title: "Song", artist: "周杰伦" }, lrclibOnly, true), true);
});

test("the collapsed island's line: none before the first line or in a break, and when it changes", () => {
  const lines = parseLrc("[00:01.00]故事的小黄花\n[00:05.00] \n[00:07.00]从出生那年就飘着");
  assert.deepEqual(lyricAt(lines, 500), { index: -1, text: null, nextAt: 1_000 });
  assert.deepEqual(lyricAt(lines, 2_000), { index: 0, text: "故事的小黄花", nextAt: 5_000 });
  assert.deepEqual(lyricAt(lines, 6_000), { index: 1, text: null, nextAt: 7_000 });
  assert.deepEqual(lyricAt(lines, 9_000), { index: 2, text: "从出生那年就飘着", nextAt: null });
  assert.equal(longestLyric(lines), "从出生那年就飘着");
  assert.equal(longestLyric([]), "");
});

test("LyricLine only attaches island__lyric--center when centerLyric is enabled and showTitle is off", () => {
  let registered = null;
  let state = null;
  const code = ts.transpileModule(readFileSync(new URL("../../../src/desktop/ui/features/media/plugin/line.tsx", import.meta.url), "utf8"), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX },
  }).outputText;
  const modules = {
    "react/jsx-runtime": { jsx: (type, props, key) => ({ type, props, key }), jsxs: (type, props, key) => ({ type, props, key }) },
    "lucide-react": { Music2: "Music2" },
    "../../plugin-kernel/slots": { defineSlot: () => ({ add(entry) { registered = entry.component; } }) },
    "../lyrics/KaraokeText": { KaraokeText: "KaraokeText" },
    "./islandState": { mediaIsland: { use: () => state } },
    "./owner.ts": { OWNER: "media" },
  };
  runInNewContext(code, { exports: {}, require: (id) => modules[id] });
  state = { lyricLine: { text: "时光止步岁月停留", index: 0, longest: "时光止步岁月停留" }, centerLyric: false };
  assert.equal(registered({ showTitle: false }).props.className, "island__agent-session island__lyric");
  state = { lyricLine: { text: "时光止步岁月停留", index: 0, longest: "时光止步岁月停留" }, centerLyric: true };
  assert.equal(registered({ showTitle: false }).props.className, "island__agent-session island__lyric island__lyric--center");
  assert.equal(registered({ showTitle: true }).props.className, "island__agent-session island__lyric");
});

test("at double speed the position and the word fill move twice as fast", () => {
  const state = { positionMs: 10_000, durationMs: 60_000, updatedAt: 1000, playbackStatus: "playing", playbackRate: 2 };
  assert.equal(playbackPosition(state, 3000), 14_000);
  assert.equal(playbackPosition({ ...state, playbackRate: 0 }, 3000), 12_000);
  assert.deepEqual(wordFill({ startMs: 3000, endMs: 4000, text: "x" }, 1000, 2), { delayMs: 1000, durationMs: 500 });
});
