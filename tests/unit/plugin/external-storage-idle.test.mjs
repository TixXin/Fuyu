import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { messagesV1 } from "../../../packages/plugin-services/src/index.mjs";
import { apply } from "../../../plugins/v3/official/external-storage/src/host.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-ext-storage-idle-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

test("external-storage skips redundant polling while native watcher is healthy, and stops watcher when promptOnInsert is off and no windows are connected", async () => {
  const dataDir = join(scratch, "host-idle-data");
  mkdirSync(dataDir, { recursive: true });
  writeFileSync(join(dataDir, "config.json"), JSON.stringify({ promptOnInsert: false }), "utf8");

  let watchStarts = 0;
  let watchStops = 0;
  let listCalls = 0;
  let interestListener = null;
  let intervalCalls = 0;
  let activeIntervals = 0;
  let triggerLost = null;
  const timers = [];
  const handlers = new Map();

  const ctx = {
    dataDir,
    clients: { handle: (m, fn) => handlers.set(m, fn), publish: () => {} },
    commands: { register: () => {} },
    services: {
      provide: () => ({
        emit: () => true,
        onInterest: (listener) => {
          interestListener = listener;
          listener([]);
          return () => {};
        },
        dispose: async () => {},
      }),
      get: (def) => (def === messagesV1 ? { notify: async () => ({ shown: true, receivedAt: 0 }), on: () => () => {} } : {}),
    },
    setTimeout: (fn, ms) => {
      const entry = { fn, ms, cancelled: false };
      timers.push(entry);
      return () => {
        entry.cancelled = true;
      };
    },
    setInterval: () => {
      intervalCalls += 1;
      activeIntervals += 1;
      return async () => {
        activeIntervals -= 1;
      };
    },
  };

  apply(ctx, {
    platform: "win32",
    listDrives: async () => {
      listCalls += 1;
      return [];
    },
    watchDrives: (_onChange, onLost) => {
      watchStarts += 1;
      triggerLost = onLost;
      return () => {
        watchStops += 1;
      };
    },
  });

  assert.equal(watchStarts, 0);
  assert.equal(activeIntervals, 0);
  assert.equal(listCalls, 0);

  interestListener(["connected"]);
  assert.equal(watchStarts, 1);
  assert.equal(activeIntervals, 0);

  interestListener([]);
  assert.equal(watchStops, 0);
  const idleTimer = timers.find((entry) => !entry.cancelled && entry.ms >= 10_000);
  assert.ok(idleTimer);
  idleTimer.fn();
  assert.equal(watchStops, 1);

  await handlers.get("setConfig")({ promptOnInsert: true });
  assert.equal(watchStarts, 2);
  assert.equal(intervalCalls, 0);

  triggerLost?.();
  assert.equal(activeIntervals, 1);
});

test("external-storage on macOS only rescans volumes when /Volumes directory entries actually change", async () => {
  const dataDir = join(scratch, "host-mac-data");
  mkdirSync(dataDir, { recursive: true });

  let listCalls = 0;
  let volumeNames = ["Macintosh HD"];
  let intervalCb = null;
  const ctx = {
    dataDir,
    clients: { handle: () => {}, publish: () => {} },
    commands: { register: () => {} },
    services: {
      provide: () => ({
        emit: () => true,
        onInterest: (listener) => {
          listener([]);
          return () => {};
        },
        dispose: async () => {},
      }),
      get: (def) => (def === messagesV1 ? { notify: async () => ({ shown: true, receivedAt: 0 }), on: () => () => {} } : {}),
    },
    setTimeout: () => () => {},
    setInterval: (fn) => {
      intervalCb = fn;
      return async () => {};
    },
  };

  apply(ctx, {
    platform: "darwin",
    listDrives: async () => {
      listCalls += 1;
      return [];
    },
    watchDrives: () => () => {},
    readVolumeNames: () => [...volumeNames],
  });

  await new Promise((r) => setTimeout(r, 20));
  assert.equal(listCalls, 1);
  assert.ok(intervalCb);
  await intervalCb();
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(listCalls, 1);

  volumeNames = ["Macintosh HD", "TravelUSB"];
  await intervalCb();
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(listCalls, 2);
});
