import assert from "node:assert/strict";
import test from "node:test";
import { appearanceV1, mediaV1, timersV1 } from "@fuyu/plugin-services";
import { watchPetSources } from "../../../src/desktop/ui/features/center-pattern/petMoodSources.ts";

function fakeServices(clients) {
  const present = new Set(Object.keys(clients));
  const watchers = new Set();
  const listeners = new Map();
  return {
    has: (name) => present.has(name),
    get: (definition) => ({
      ...clients[definition.name],
      on: (event, listener) => {
        const key = `${definition.name}:${event}`;
        listeners.set(key, listener);
        return () => listeners.delete(key);
      },
    }),
    watch: (listener) => {
      watchers.add(listener);
      return () => watchers.delete(listener);
    },
    leave: (name) => {
      present.delete(name);
      for (const listener of watchers) listener();
    },
    open: () => watchers.size + listeners.size,
  };
}

const settle = () => new Promise((resolve) => setImmediate(resolve));

test("a pet stops being busy when the music, timer or plugin that kept it busy is turned off", async () => {
  const mood = { id: "m", source: "p", mood: "playing", priority: 1, updatedAt: 1, expiresAt: null, plugin: "p" };
  const services = fakeServices({
    [appearanceV1.name]: { moods: async () => [mood] },
    [mediaV1.name]: { nowPlaying: async () => ({ playing: true }) },
    [timersV1.name]: { list: async () => ({ timers: [{ runningSince: 1, hidden: false }] }) },
  });
  const seen = {};
  const stop = watchPetSources(services, {
    moods: (entries) => (seen.moods = entries.length),
    musicPlaying: (playing) => (seen.music = playing),
    timerRunning: (running) => (seen.timer = running),
  });
  await settle();
  assert.deepEqual(seen, { moods: 1, music: true, timer: true });
  services.leave(mediaV1.name);
  await settle();
  assert.deepEqual(seen, { moods: 1, music: false, timer: true });
  services.leave(timersV1.name);
  services.leave(appearanceV1.name);
  await settle();
  assert.deepEqual(seen, { moods: 0, music: false, timer: false });
  stop();
  assert.equal(services.open(), 0);
});
