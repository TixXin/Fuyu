import assert from "node:assert/strict";
import test from "node:test";
import { normalizeSettings } from "../../src/lib/settings/settings.ts";
import { TASKBAR_LYRICS_ICON_WIDTH, TASKBAR_LYRICS_WIDTH, taskbarLyricsWidth } from "../../src/features/media/taskbar/taskbarLyricsActive.ts";
import { handleTaskbarLyricsRequest } from "../../src/features/media/taskbar/taskbarLyricsRequest.ts";
import { CLICK_FOCUS_RETRY_MS, createClickFocusController, startClickFocus } from "../../src/windows/island/clickFocus.ts";
import { BLUR_WATCH_MS, watchCollapseOnBlur } from "../../src/windows/island/collapseOnBlur.ts";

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

test("opening music from the taskbar lyrics focuses the island while transport buttons do not steal focus", () => {
  const commands = [];
  const sentFeeds = [];
  let openedMusic = 0;
  let focusCalls = 0;
  const currentFeed = feed({});
  const handlers = {
    feed: currentFeed,
    runMediaCommand: (command) => {
      commands.push(command);
    },
    openMusic: () => {
      openedMusic += 1;
    },
    focusIsland: () => {
      focusCalls += 1;
      return Promise.resolve(true);
    },
    sendFeed: (payload) => {
      sentFeeds.push(payload);
    },
  };

  handleTaskbarLyricsRequest("previous", handlers);
  handleTaskbarLyricsRequest("play-pause", handlers);
  handleTaskbarLyricsRequest("next", handlers);
  handleTaskbarLyricsRequest("sync", handlers);
  assert.deepEqual(commands, ["media_previous", "media_play_pause", "media_next"]);
  assert.deepEqual(sentFeeds, [currentFeed]);
  assert.equal(openedMusic, 0);
  assert.equal(focusCalls, 0);

  handleTaskbarLyricsRequest("open", handlers);
  assert.equal(openedMusic, 1);
  assert.equal(focusCalls, 1);
});

test("click focus wakes a tray-hidden island first, retries while the button is held, and cancels cleanly", async () => {
  const steps = [];
  const timers = [];
  let nextId = 1;
  let tries = 0;

  const task = startClickFocus(
    async () => {
      tries += 1;
      steps.push(`focus:${tries}`);
      return tries >= 3;
    },
    {
      wake: async () => {
        steps.push("wake");
      },
      setTimer: (callback, ms) => {
        const id = nextId++;
        timers.push({ id, callback, ms });
        return id;
      },
      clearTimer: (id) => {
        const index = timers.findIndex((entry) => entry.id === id);
        if (index >= 0) timers.splice(index, 1);
      },
    },
  );

  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(steps, ["wake", "focus:1"]);
  assert.equal(timers.length, 1);
  assert.equal(timers[0].ms, CLICK_FOCUS_RETRY_MS);

  timers.shift().callback();
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(steps, ["wake", "focus:1", "focus:2"]);
  assert.equal(timers.length, 1);

  timers.shift().callback();
  assert.equal(await task.promise, true);
  assert.deepEqual(steps, ["wake", "focus:1", "focus:2", "focus:3"]);
  assert.equal(timers.length, 0);

  const cancelledTimers = [];
  const aborted = startClickFocus(
    async () => false,
    {
      setTimer: (callback, ms) => {
        const id = nextId++;
        cancelledTimers.push({ id, callback, ms });
        return id;
      },
      clearTimer: (id) => {
        const index = cancelledTimers.findIndex((entry) => entry.id === id);
        if (index >= 0) cancelledTimers.splice(index, 1);
      },
    },
  );
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(cancelledTimers.length, 1);
  aborted.cancel();
  assert.equal(cancelledTimers.length, 0);
  assert.equal(await aborted.promise, false);

  const controllerTimers = [];
  const controller = createClickFocusController({
    isVisible: async () => true,
    showReady: async () => undefined,
    takeFocus: async () => false,
    setTimer: (callback, ms) => {
      const id = nextId++;
      controllerTimers.push({ id, callback, ms });
      return id;
    },
    clearTimer: (id) => {
      const index = controllerTimers.findIndex((entry) => entry.id === id);
      if (index >= 0) controllerTimers.splice(index, 1);
    },
  });
  const pendingFocus = controller.focus();
  assert.equal(controller.isPending(), true);
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(controllerTimers.length, 1);
  controller.cancel();
  assert.equal(controller.isPending(), false);
  assert.equal(controllerTimers.length, 0);
  assert.equal(await pendingFocus, false);
});

test("opening music from taskbar lyrics survives tray-wake blur bounce and collapses on outside click", async () => {
  let visible = false;
  let inFront = false;
  let buttonHeld = true;
  let focusListener = null;
  let openedMusic = 0;
  let collapses = 0;
  let nextTimerId = 1;
  let stopBlurWatch = null;
  const timers = [];
  const setTimer = (callback, ms) => {
    const id = nextTimerId++;
    timers.push({ id, callback, ms });
    return id;
  };
  const clearTimer = (id) => {
    const index = timers.findIndex((entry) => entry.id === id);
    if (index >= 0) timers.splice(index, 1);
  };
  const clickFocus = createClickFocusController({
    isVisible: async () => visible,
    showReady: async () => {
      visible = true;
      focusListener?.(true);
      focusListener?.(false);
    },
    takeFocus: async () => {
      if (buttonHeld) return false;
      inFront = true;
      focusListener?.(true);
      return true;
    },
    setTimer,
    clearTimer,
  });

  handleTaskbarLyricsRequest("open", {
    feed: feed({}),
    runMediaCommand: () => undefined,
    openMusic: () => {
      openedMusic += 1;
      stopBlurWatch = watchCollapseOnBlur({
        isForeground: async () => inFront,
        isHeld: () => false,
        isFocusPending: clickFocus.isPending,
        listenFocus: async (handler) => {
          focusListener = handler;
          return () => {
            if (focusListener === handler) focusListener = null;
          };
        },
        onCollapse: () => {
          collapses += 1;
        },
        setTimer,
        clearTimer,
      });
    },
    focusIsland: clickFocus.focus,
    sendFeed: () => undefined,
  });

  await new Promise((resolve) => setImmediate(resolve));
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(visible, true);
  assert.equal(openedMusic, 1);
  assert.equal(clickFocus.isPending(), true);
  assert.equal(collapses, 0);
  assert.ok(timers.some((entry) => entry.ms === BLUR_WATCH_MS));

  buttonHeld = false;
  const retry = timers.find((entry) => entry.ms === CLICK_FOCUS_RETRY_MS);
  assert.ok(retry);
  clearTimer(retry.id);
  retry.callback();
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(inFront, true);
  assert.equal(clickFocus.isPending(), false);
  assert.equal(collapses, 0);

  inFront = false;
  focusListener?.(false);
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(collapses, 1);

  stopBlurWatch?.();
});
