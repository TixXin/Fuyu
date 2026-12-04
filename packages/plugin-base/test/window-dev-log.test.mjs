import assert from "node:assert/strict";
import { existsSync, readFileSync, realpathSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { after, test } from "node:test";
import { createDevLog, DEV_LOG_BATCH } from "../src/client/dev-log.mjs";
import { DevLog, devLogFile, WINDOW_TEXT_LIMIT } from "../src/host/dev-log.mjs";
import { workspace } from "./workspace.mjs";

const cleanup = [];
after(() => cleanup.reverse().forEach((step) => step()));

const CLIENT = `export function speak() {
  console.log("hi from the island", { count: 2 });
  console.warn("careful");
}
export function boom() {
  throw new Error("boom in a click handler");
}
export function later() {
  return new Promise((_, reject) => reject(new Error("rejected in a fetch")));
}
`;

function fakeConsole() {
  const seen = [];
  const methods = ["log", "info", "debug", "trace", "warn", "error"];
  const saved = Object.fromEntries(methods.map((method) => [method, console[method]]));
  for (const method of methods) {
    console[method] = function (...args) {
      seen.push([method, ...args]);
    };
  }
  cleanup.push(() => Object.assign(console, saved));
  return { seen, console };
}

async function setup() {
  const made = workspace({ "dev/@ann/chatty/dist/client.mjs": CLIENT, "packages/@ann/quiet/dist/client.mjs": CLIENT });
  cleanup.push(made.remove);
  const root = realpathSync(made.dir);
  const base = pathToFileURL(root).href;
  const chatty = await import(pathToFileURL(join(root, "dev/@ann/chatty/dist/client.mjs")).href);
  const quiet = await import(pathToFileURL(join(root, "packages/@ann/quiet/dist/client.mjs")).href);
  const sent = [];
  const fake = fakeConsole();
  const scope = new EventTarget();
  const devLog = createDevLog({ base, send: (plugin, records) => sent.push([plugin, records]), scope, consoleObject: fake.console, flushMs: 5 });
  return { made, base, chatty, quiet, sent, fake, scope, devLog };
}

function errorEvent(type, fields) {
  return Object.assign(new Event(type), fields);
}

test("a window sends the console output and errors of development plugins to the host, found by their file in the stack", async () => {
  const { chatty, quiet, sent, fake, scope, devLog } = await setup();
  const original = fake.console.log;
  devLog.track({ id: "@ann/chatty#island", plugin: "@ann/chatty", path: "dev/@ann/chatty/dist/client.mjs" });
  devLog.track({ id: "@ann/quiet#island", plugin: "@ann/quiet", path: "packages/@ann/quiet/dist/client.mjs" });
  assert.deepEqual(devLog.tracked(), ["@ann/chatty"], "only plugins served from dev/ are watched");
  assert.notEqual(fake.console.log, original);

  chatty.speak();
  quiet.speak();
  fake.console.log("the window's own line");
  try {
    chatty.boom();
  } catch (error) {
    scope.dispatchEvent(errorEvent("error", { error, message: error.message }));
  }
  await chatty.later().catch((reason) => scope.dispatchEvent(errorEvent("unhandledrejection", { reason })));
  devLog.flush();

  assert.equal(fake.seen.length, 5, "every console call still reaches the real console");
  assert.equal(sent.length, 1);
  const [plugin, records] = sent[0];
  assert.equal(plugin, "@ann/chatty");
  assert.deepEqual(
    records.map(({ level, source }) => [level, source]),
    [
      ["info", "console"],
      ["warn", "console"],
      ["error", "error"],
      ["error", "rejection"],
    ],
  );
  assert.equal(records[0].text, 'hi from the island {"count":2}');
  assert.match(records[2].text, /boom in a click handler/);
  assert.match(records[3].text, /^unhandled rejection: Error: rejected in a fetch/);

  devLog.untrack("@ann/chatty#island");
  assert.equal(fake.console.log, original, "the console is put back once no development plugin is loaded");
  chatty.speak();
  devLog.flush();
  assert.equal(sent.length, 1);
});

test("a noisy development plugin is cut to one batch per flush and told how many lines were dropped", async () => {
  const { sent, devLog } = await setup();
  const entry = { id: "@ann/chatty#settings", plugin: "@ann/chatty", path: "dev/@ann/chatty/dist/client.mjs" };
  devLog.track(entry);
  for (let n = 0; n < DEV_LOG_BATCH + 7; n += 1) devLog.report(entry, { level: "info", source: "console", text: `line ${n}` });
  devLog.flush();
  const records = sent[0][1];
  assert.equal(records.length, DEV_LOG_BATCH + 1);
  assert.equal(records.at(-1).text, "dropped 7 more lines from this window");
});

test("the host writes window records of development plugins with the window name, and nothing for other plugins", () => {
  const made = workspace({ "data/.keep": "" });
  cleanup.push(made.remove);
  const dir = join(made.dir, "data");
  const ctx = { loader: { entries: () => [{ options: { id: "@ann/chatty", source: "dev" } }, { options: { id: "@ann/quiet", source: "market" } }] } };
  const log = new DevLog({ dir, ctx });
  const written = log.windowRecords("@ann/chatty", "island", [
    { level: "warn", source: "console", text: "careful" },
    { level: "info", source: "error", text: "TypeError: x is undefined" },
    { level: "loud", source: "unknown", text: "y".repeat(WINDOW_TEXT_LIMIT + 50) },
  ]);
  assert.equal(written, 3);
  assert.equal(log.windowRecords("@ann/quiet", "island", [{ level: "info", source: "console", text: "hi" }]), 0);
  assert.equal(log.windowRecords("@ann/chatty", "island", "not a list"), 0);
  assert.equal(existsSync(devLogFile(dir, "@ann/quiet")), false);
  const lines = readFileSync(devLogFile(dir, "@ann/chatty"), "utf8")
    .replace(/\r\n/g, "\n")
    .split("\n")
    .filter(Boolean)
    .map((line) => JSON.parse(line));
  assert.deepEqual(
    lines.map(({ kind, level, source, window }) => [kind, level, source, window]),
    [
      ["log", "warn", "console", "island"],
      ["error", "error", "error", "island"],
      ["log", "info", "console", "island"],
    ],
  );
  assert.equal(lines[2].text.length, WINDOW_TEXT_LIMIT);
  log.windowRecords("@ann/chatty", "Not A Window", [{ level: "info", source: "console", text: "odd" }]);
  assert.equal(JSON.parse(readFileSync(devLogFile(dir, "@ann/chatty"), "utf8").trim().split("\n").at(-1)).window, "window");
});
