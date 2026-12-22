import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { karaokeWords, lineKaraoke } from "../../../src/desktop/ui/features/media/lyrics/lrc.ts";
import { karaokeLook, plainLyricLook } from "../../../src/desktop/ui/features/media/lyrics/lyricsSettings.ts";
import { useCurrentLyric } from "../../../src/desktop/ui/features/media/lyrics/useCurrentLyric.ts";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";

test("a line's own word times are used as they are", () => {
  const words = [{ startMs: 1_000, endMs: 1_300, text: "Oh " }, { startMs: 1_300, endMs: 2_000, text: "I" }];
  assert.equal(karaokeWords({ timeMs: 1_000, text: "Oh I", words }, 5_000, false), words);
});

test("a line without word times fills evenly, character by character in Chinese, word by word in English", () => {
  const zh = karaokeWords({ timeMs: 10_000, text: "而风声 吹到" }, 14_000, true);
  assert.deepEqual(zh.map((word) => word.text), ["而", "风", "声 ", "吹", "到"]);
  assert.equal(zh[0].startMs, 10_000);
  assert.equal(zh[zh.length - 1].endMs, 13_400);
  const en = karaokeWords({ timeMs: 0, text: "Oh I believe" }, 2_000, true);
  assert.deepEqual(en.map((word) => word.text), ["Oh ", "I ", "believe"]);
  assert.ok(en[2].endMs - en[2].startMs > en[1].endMs - en[1].startMs);
});

test("an even fill stays between 0.6 and 8 seconds and can be turned off", () => {
  assert.equal(karaokeWords({ timeMs: 0, text: "长长的间奏前一句" }, 60_000, true).at(-1).endMs, 8_000);
  assert.equal(karaokeWords({ timeMs: 0, text: "最后一句" }, null, true).at(-1).endMs, 6_800);
  assert.equal(karaokeWords({ timeMs: 0, text: "快" }, 100, true).at(-1).endMs, 600);
  assert.equal(karaokeWords({ timeMs: 0, text: "不填充" }, 3_000, false), undefined);
  assert.equal(karaokeWords({ timeMs: 0, text: "  " }, 3_000, true), undefined);
});

test("karaoke settings default to on and keep only known values", () => {
  const settings = normalizeSettings({});
  assert.equal(settings.lyricsKaraoke, true);
  assert.equal(settings.lyricsKaraokeFallback, "line");
  assert.equal(settings.lyricsKaraokeFill, "smooth");
  assert.equal(settings.lyricsKaraokeColor, "ink");
  assert.equal(settings.lyricsKaraokeDim, 45);
  assert.equal(settings.lyricsKaraokeFollow, true);
  const odd = normalizeSettings({ lyricsKaraoke: false, lyricsKaraokeColor: "rainbow", lyricsKaraokeCustomColor: "red", lyricsKaraokeDim: 99, lyricsKaraokeFill: "word" });
  assert.equal(odd.lyricsKaraoke, false);
  assert.equal(odd.lyricsKaraokeColor, "ink");
  assert.equal(odd.lyricsKaraokeCustomColor, "#ff8fab");
  assert.equal(odd.lyricsKaraokeDim, 80);
  assert.equal(odd.lyricsKaraokeFill, "word");
});

test("the look follows the colour choice; the unsung part is always the island's text, faded", () => {
  const base = normalizeSettings({ lyricsKaraokeDim: 30 });
  assert.equal(karaokeLook(base, "#ffffff").lit, "#ffffff");
  assert.equal(karaokeLook(base, "#ffffff").dim, "color-mix(in srgb, #ffffff 30%, transparent)");
  assert.match(karaokeLook({ ...base, lyricsKaraokeColor: "accent" }).lit, /--color-accent/);
  assert.equal(karaokeLook({ ...base, lyricsKaraokeColor: "custom", lyricsKaraokeCustomColor: "#ff0000" }).lit, "#ff0000");
});

test("following the cover colour tints the text and accent highlights, but never overrides a custom colour", () => {
  const base = normalizeSettings({});
  const cases = [
    ["ink", false, "#ffffff"],
    ["accent", false, "var(--color-accent, #74d6ff)"],
    ["custom", false, "#ff0000"],
    ["ink", true, "var(--cover-accent, #ffffff)"],
    ["accent", true, "var(--cover-accent, var(--color-accent, #74d6ff))"],
    ["custom", true, "#ff0000"],
  ];
  for (const [lyricsKaraokeColor, lyricsCoverColor, lit] of cases) {
    const settings = { ...base, lyricsKaraokeColor, lyricsCoverColor, lyricsKaraokeCustomColor: "#ff0000" };
    assert.equal(karaokeLook(settings, "#ffffff").lit, lit, `${lyricsKaraokeColor} with cover ${lyricsCoverColor}`);
  }
});

test("with word highlight off, a long island line still gets word timing so it can scroll, in one plain colour", () => {
  const settings = normalizeSettings({ lyricsKaraoke: false });
  const plain = plainLyricLook(settings);
  const line = lineKaraoke({ timeMs: 0, text: "かまうふり どうでもいいふり" }, 4_000, { even: true, look: null, plain });
  assert.ok(line);
  assert.equal(line.look, plain);
  assert.equal(line.look.lit, line.look.dim);
  assert.equal(line.look.follow, true);
  assert.equal(line.words.map((word) => word.text).join(""), "かまうふり どうでもいいふり");
});

test("with word highlight on but no fake fill, a line without word times scrolls plainly instead of being cut off", () => {
  const settings = normalizeSettings({ lyricsKaraokeFallback: "none" });
  const look = karaokeLook(settings);
  const plain = plainLyricLook(settings);
  assert.equal(lineKaraoke({ timeMs: 0, text: "没有逐字时间" }, 3_000, { even: false, look, plain }).look, plain);
  const words = [{ startMs: 0, endMs: 500, text: "有" }];
  assert.equal(lineKaraoke({ timeMs: 0, text: "有", words }, 3_000, { even: false, look, plain }).look, look);
  assert.equal(lineKaraoke({ timeMs: 0, text: "没有" }, 3_000, null), undefined);
});

test("a reading newer than the hook's own clock is not counted twice by the word highlight", () => {
  const updatedAt = Date.now() + 5_000;
  const media = { playbackStatus: "playing", positionMs: 10_500, durationMs: 200_000, updatedAt, playbackRate: 2 };
  let current;
  const Probe = () => {
    current = useCurrentLyric([{ timeMs: 10_000, text: "而风声 吹到" }], media, 0, true, { even: true, look: { fill: "smooth" } });
    return null;
  };
  renderToStaticMarkup(createElement(Probe));
  assert.equal(current.karaoke.positionMs, 10_500);
  assert.equal(current.karaoke.sampledAt, updatedAt);
});
