import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { TASKBAR_LYRICS_ICON_WIDTH, TASKBAR_LYRICS_WIDTH, taskbarLyricsWidth } from "../../../src/desktop/ui/features/media/taskbar/taskbarLyricsActive.ts";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");

const feed = (state, idle = "hide") => ({ state: { playbackStatus: "playing", title: "Song", ...state }, lines: null, offsetMs: 0, karaoke: null, content: "both", idle });

test("settings saved before the taskbar lyrics keep it off with the default look", () => {
  const settings = normalizeSettings({ lyricsOnIsland: true });
  assert.equal(settings.lyricsTaskbar, false);
  assert.equal(settings.lyricsTaskbarContent, "both");
  assert.equal(settings.lyricsTaskbarIdle, "hide");
});

test("unknown taskbar lyrics values fall back instead of passing through", () => {
  const settings = normalizeSettings({ lyricsTaskbar: "yes", lyricsTaskbarContent: "cover", lyricsTaskbarIdle: "dim" });
  assert.equal(settings.lyricsTaskbar, false);
  assert.equal(settings.lyricsTaskbarContent, "both");
  assert.equal(settings.lyricsTaskbarIdle, "hide");
  const kept = normalizeSettings({ lyricsTaskbar: true, lyricsTaskbarContent: "song", lyricsTaskbarIdle: "icon" });
  assert.deepEqual([kept.lyricsTaskbar, kept.lyricsTaskbarContent, kept.lyricsTaskbarIdle], [true, "song", "icon"]);
});

test("the strip takes no taskbar room when nothing plays unless it should leave an icon", () => {
  assert.equal(taskbarLyricsWidth(null), null);
  assert.equal(taskbarLyricsWidth(feed({ playbackStatus: "unavailable", title: null })), null);
  assert.equal(taskbarLyricsWidth(feed({ playbackStatus: "unavailable", title: null }, "icon")), TASKBAR_LYRICS_ICON_WIDTH);
  assert.equal(taskbarLyricsWidth(feed({ playbackStatus: "paused" })), TASKBAR_LYRICS_WIDTH);
  assert.equal(taskbarLyricsWidth(feed({})), TASKBAR_LYRICS_WIDTH);
});

test("clicking taskbar lyrics opens the music page and requests island click focus", async () => {
  const raw = readFileSync(path.join(ROOT, "src/desktop/ui/features/media/plugin/runners.tsx"), "utf8");
  const code = ts.transpileModule(raw, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX },
  }).outputText;

  let runnerComponent = null;
  let openMusicHandler = null;
  const noop = () => {};
  const stubMod = new Proxy({}, { get: (_t, key) => (key === "__esModule" ? true : noop) });
  const exports = {};
  const module = { exports };

  runInNewContext(code, {
    exports,
    module,
    console,
    require: (spec) => {
      if (spec === "react") {
        return { useMemo: (fn) => fn(), useCallback: (fn) => fn, useState: (value) => [value, noop] };
      }
      if (spec === "../../../i18n") {
        return { useTranslation: () => ({ onboarding: { demo: {} }, island: { music: "Music", hoverPreviewCard: { pause: "Pause", play: "Play", nextTrack: "Next" } } }) };
      }
      if (spec === "../../plugin-kernel/slots") {
        return { defineSlot: () => ({ add: (entry) => { runnerComponent = entry.component; } }) };
      }
      if (spec === "../../plugin-kernel/useIslandContributions") {
        return { useIslandAction: noop, useIslandContributions: noop };
      }
      if (spec === "../../plugin-kernel/useTextRanks") {
        return { useTextRanks: () => ({ lyrics: 1 }) };
      }
      if (spec === "../useMediaState") {
        return { useMediaState: () => ({ mediaState: { available: false, audioActive: false, playbackStatus: "paused", title: "", artist: "", album: "", thumbnail: null }, runMediaCommand: noop, applyAudioLevel: noop }) };
      }
      if (spec === "../useIslandLyrics") {
        return { useIslandLyrics: () => ({ lyrics: { lines: null, offsetMs: 0 }, lyricLine: null }) };
      }
      if (spec === "../useAudible") return { useAudible: () => false };
      if (spec === "../useAudioLevel") return { useAudioLevel: noop };
      if (spec === "../useCoverColor") return { useCoverColor: () => null, coverAccentVariables: () => ({}) };
      if (spec === "../usePublishTrackArt") return { usePublishTrackArt: noop };
      if (spec === "../taskbar/useTaskbarLyricsLink") {
        return {
          useTaskbarLyricsLink: (_settings, openMusic, alignPosition) => {
            openMusicHandler = openMusic;
            return alignPosition;
          },
        };
      }
      if (spec === "./islandState") {
        return { mediaIsland: { useProvide: noop }, useLyricWidgetsShown: () => false };
      }
      if (spec === "./lyricLine") return { lyricLineContribution: () => null };
      if (spec === "./playbackContribution") return { playbackContribution: () => null };
      if (spec === "./owner.ts") return { OWNER: "media" };
      return stubMod;
    },
  });

  assert.ok(runnerComponent);
  const opened = [];
  let focusCalls = 0;
  const takeClickFocus = async () => {
    focusCalls += 1;
    return true;
  };
  const props = {
    mode: "collapsed",
    isTucked: false,
    page: "todo",
    barText: true,
    settings: normalizeSettings({ musicEnabled: true, lyricsTaskbar: true }),
    features: { music: true },
    demo: { active: false, startedAt: 0 },
    background: "#000000",
    accent: null,
    openIslandPage: (page) => opened.push(page),
    takeClickFocus,
  };
  runnerComponent(props);
  assert.equal(openMusicHandler, null, "a window that is not the island answers the request");

  runnerComponent({
    ...props,
    openExternalPage: (page) => {
      opened.push(page);
      void takeClickFocus();
    },
  });

  assert.equal(typeof openMusicHandler, "function");
  openMusicHandler();
  await Promise.resolve();
  assert.deepEqual(opened, ["music"]);
  assert.equal(focusCalls, 1);
});
