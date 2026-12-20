import assert from "node:assert/strict";
import { appendFileSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { devLogFile as hostDevLogFile, DEV_LOG_DIR as HOST_DEV_LOG_DIR, DEV_LOG_HOST as HOST_DEV_LOG_HOST } from "../../plugin-base/src/host/dev-log.mjs";
import { dev, run } from "../src/index.mjs";
import { ConsoleError } from "../src/console/client.mjs";
import { inspectHost, showDevLog } from "../src/devlog/commands.mjs";
import { formatRecord } from "../src/devlog/format.mjs";
import { openInspector } from "../src/devlog/inspect.mjs";
import { DEV_LOG_DIR, DEV_LOG_HOST, devLogFile, followDevLog, hostInfoFile } from "../src/devlog/read.mjs";
import { capture, copyFixture, tempDir } from "./helpers.mjs";

const line = (record) => `${JSON.stringify(record)}\n`;

function watchCapture(cwd) {
  const base = capture(cwd);
  const listeners = new Set();
  const notify = () => {
    for (const check of [...listeners]) check();
  };
  const wrap = (stream) => ({
    write: (text) => {
      stream.write(text);
      notify();
    },
  });
  return {
    io: { ...base.io, stdout: wrap(base.io.stdout), stderr: wrap(base.io.stderr) },
    stdout: base.stdout,
    stderr: base.stderr,
    notify,
    waitFor(check, failWith) {
      return new Promise((resolve, reject) => {
        const inspect = () => {
          const failure = failWith?.();
          if (failure) {
            listeners.delete(inspect);
            reject(failure);
            return;
          }
          if (check()) {
            listeners.delete(inspect);
            resolve();
          }
        };
        listeners.add(inspect);
        inspect();
      });
    },
  };
}

function writeLog(dataDir, id, records) {
  const file = devLogFile(dataDir, id);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, records.map(line).join(""));
  return file;
}

test("the command line reads the files where the plugin host writes development logs", () => {
  const dataDir = tempDir();
  assert.equal(devLogFile(dataDir, "@someone/fuyu-hello"), hostDevLogFile(dataDir, "@someone/fuyu-hello"));
  assert.equal(DEV_LOG_DIR, HOST_DEV_LOG_DIR);
  assert.equal(DEV_LOG_HOST, HOST_DEV_LOG_HOST);
});

test("following a log prints whole lines as they arrive, across a split character and after the file moves to .old", () => {
  const file = devLogFile(tempDir(), "@someone/fuyu-hello");
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, line({ at: 1, kind: "log", level: "info", text: "before following" }));
  const seen = [];
  const follower = followDevLog(file, (record) => seen.push(record.text));
  const text = line({ at: 2, kind: "log", level: "info", text: "浮屿 says hi" });
  const bytes = Buffer.from(text);
  appendFileSync(file, bytes.subarray(0, bytes.indexOf(Buffer.from("屿")) + 1));
  follower.tick();
  assert.deepEqual(seen, [], "half a line is held back");
  appendFileSync(file, bytes.subarray(bytes.indexOf(Buffer.from("屿")) + 1));
  follower.tick();
  assert.deepEqual(seen, ["浮屿 says hi"]);
  renameSync(file, `${file}.old`);
  writeFileSync(file, line({ at: 3, kind: "log", level: "info", text: "after the move" }));
  follower.tick();
  follower.close();
  assert.deepEqual(seen, ["浮屿 says hi", "after the move"]);
});

test("logs prints the recent lines of a development plugin, readable or as JSON", async () => {
  const dir = copyFixture();
  const dataDir = tempDir();
  writeLog(dataDir, "@someone/fuyu-hello", [
    { at: 1, kind: "status", level: "info", state: "loading" },
    { at: 2, kind: "status", level: "info", state: "running" },
    { at: 3, kind: "log", level: "info", source: "console", text: "first" },
    { at: 4, kind: "error", level: "error", text: "Error: boom" },
  ]);
  const plain = capture(dir);
  assert.equal(await run(["logs", "--data-dir", dataDir, "--lines", "3"], plain.io), 0, plain.stderr());
  assert.match(plain.stdout(), /status running\n.*info +first\n$/);
  assert.match(plain.stderr(), /error +Error: boom/, "errors go to standard error");
  assert.doesNotMatch(plain.stdout(), /loading/, "the loading step in between states is left out");

  const json = capture(dir);
  assert.equal(await run(["logs", "--data-dir", dataDir, "--lines", "0", "--json"], json.io), 0);
  assert.equal(json.stdout().trim().split("\n").length + json.stderr().trim().split("\n").length, 4);

  const none = capture(dir);
  assert.equal(await run(["logs", "--data-dir", tempDir()], none.io), 0);
  assert.match(none.stdout(), /no development log for @someone\/fuyu-hello/);
});

test("a record reads as time, kind and what happened", () => {
  const at = new Date(2026, 11, 3, 9, 5, 7).getTime();
  assert.equal(formatRecord({ at, kind: "status", level: "error", state: "failed", error: "Error: nope" }), "09:05:07 status failed: Error: nope");
  assert.equal(formatRecord({ at, kind: "status", level: "info", state: "waiting", waitingFor: ["weather/v1"] }), "09:05:07 status waiting for weather/v1");
  assert.equal(formatRecord({ at, kind: "log", level: "warn", source: "logger", name: "app", text: "slow" }), "09:05:07 warn   [app] slow");
  assert.equal(formatRecord({ at, kind: "reload", level: "info" }, { color: true }), "\x1b[36m09:05:07 reload reloaded the new build\x1b[0m");
  assert.equal(formatRecord({ at, kind: "error", level: "error", source: "error", window: "island", text: "TypeError: x is undefined" }), "09:05:07 error  (island) TypeError: x is undefined");
  assert.equal(formatRecord({ at, kind: "log", level: "info", source: "console", window: "settings", text: "hi" }), "09:05:07 info   (settings) hi");
});

test("--inspect asks the running plugin host to open its inspector, and says why when it cannot", () => {
  const dataDir = tempDir();
  assert.throws(() => openInspector(dataDir, { debugProcess: () => assert.fail("no host to ask") }), /no plugin host has written/);
  mkdirSync(dirname(hostInfoFile(dataDir)), { recursive: true });
  writeFileSync(hostInfoFile(dataDir), JSON.stringify({ pid: 4242, node: "24.0.0" }));
  assert.throws(() => openInspector(dataDir, { alive: () => false, debugProcess: () => assert.fail("the host is gone") }), /no longer running/);
  const asked = [];
  assert.deepEqual(openInspector(dataDir, { alive: () => true, debugProcess: (pid) => asked.push(pid) }), { pid: 4242, node: "24.0.0", port: 9229 });
  assert.deepEqual(asked, [4242]);
});

test("inspectHost prefers the authenticated dev console and falls back to _debugProcess for older hosts", async () => {
  const dataDir = tempDir();
  mkdirSync(dirname(hostInfoFile(dataDir)), { recursive: true });
  writeFileSync(hostInfoFile(dataDir), JSON.stringify({ pid: 4242, node: "26.12.0" }));

  const lines = [];
  const out = { out: (text) => lines.push(text) };
  const calls = [];
  const opened = await inspectHost(dataDir, out, {
    ask: async (_dir, payload) => {
      calls.push(payload);
      return { pid: 4242, node: "26.12.0", port: 9229, url: "ws://127.0.0.1:9229/id" };
    },
    debugProcess: () => assert.fail("_debugProcess must not run when the dev console opens the inspector"),
  });
  assert.deepEqual(calls, [{ op: "inspect" }]);
  assert.deepEqual(opened, { pid: 4242, node: "26.12.0", port: 9229 });
  assert.match(lines[0], /process 4242.*127\.0\.0\.1:9229/);

  const fallbackPids = [];
  const legacy = await inspectHost(dataDir, { out: () => {} }, {
    ask: async () => {
      throw new ConsoleError("no-method", "old host");
    },
    alive: () => true,
    debugProcess: (pid) => fallbackPids.push(pid),
  });
  assert.deepEqual(fallbackPids, [4242]);
  assert.deepEqual(legacy, { pid: 4242, node: "26.12.0", port: 9229 });

  const noConsolePids = [];
  const hostOnly = await inspectHost(dataDir, { out: () => {} }, {
    waitMs: 40,
    pollMs: 10,
    ask: async () => {
      throw new ConsoleError("no-host", "no console.json");
    },
    alive: () => true,
    debugProcess: (pid) => noConsolePids.push(pid),
  });
  assert.deepEqual(noConsolePids, [4242]);
  assert.deepEqual(hostOnly, { pid: 4242, node: "26.12.0", port: 9229 });
});

test("dev with a running host prints the plugin's own output and its reload after an edit", async () => {
  const dir = copyFixture("hello", (root) => {
    const host = join(root, "src/host.ts");
    writeFileSync(host, readFileSync(host, "utf8").replace('super(ctx, "hello");', 'super(ctx, "hello");\n    console.log("constructed with", greeting("you", 0));'));
  });
  const dataDir = tempDir();
  const out = watchCapture(dir);
  let rebuilds = 0;
  let failure = null;
  const session = await dev(dir, {
    dataDir,
    debounceMs: 20,
    onError: (error) => {
      failure = error instanceof Error ? error : new Error(String(error));
      out.notify();
    },
    onRebuild: () => {
      rebuilds += 1;
      out.notify();
    },
  });
  const shown = showDevLog({ dataDir, id: session.id, io: out.io, out: { out: (text) => out.io.stdout.write(`${text}\n`), show: (path) => path } });
  const host = await startHost({ dir: dataDir, watch: true });
  const offStatus = host.watchStatus((list) => {
    const entry = list.find((item) => item.id === session.id);
    if (entry?.state === "failed") failure = new Error(entry.error ?? "plugin failed");
    shown.tick();
    out.notify();
  });
  const failWith = () => failure;
  try {
    await host.settle();
    shown.tick();
    await out.waitFor(() => /status running/.test(out.stdout()) && /constructed with hello you/.test(out.stdout()), failWith);
    writeFileSync(join(dir, "src/greeting.ts"), readFileSync(join(dir, "src/greeting.ts"), "utf8").replace("hello ${who", "welcome ${who"));
    await out.waitFor(() => rebuilds >= 1, failWith);
    await out.waitFor(() => /reload reloaded the new build/.test(out.stdout()) && /constructed with welcome you/.test(out.stdout()), failWith);
  } finally {
    offStatus();
    shown.close();
    await session.close({ clean: true });
    await host.stop();
  }
});
