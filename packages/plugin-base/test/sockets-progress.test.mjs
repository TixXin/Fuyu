import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { defineService } from "@fuyu/plugin-base/services";
import { config, until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const streamV1 = defineService("demo.stream/v1", { methods: { write: { progress: true }, plain: true }, events: {} });

async function startHostWithStreamer() {
  const space = workspace({
    "streamer.mjs": `export const name = "streamer";
export function apply(ctx) {
  ctx.services.provide({ name: "demo.stream/v1", methods: { write: { progress: true }, plain: {} }, events: {} }, {
    write: async ({ pieces }, caller) => {
      for (const piece of pieces) {
        caller.progress({ piece });
        await new Promise((resolve) => setTimeout(resolve, 5));
      }
      return { count: pieces.length };
    },
    plain: (_params, caller) => {
      caller.progress({ piece: "ignored" });
      return { ok: true };
    },
  });
}
`,
    "plugins.yml": config([{ id: "streamer", name: "./streamer.mjs" }]),
  });
  const main = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
  const child = spawn(process.execPath, ["--disallow-code-generation-from-strings", main, "--dir", space.dir], { stdio: ["pipe", "pipe", "inherit"] });
  const exited = once(child, "exit");
  cleanup.push(async () => {
    child.kill();
    await exited;
    space.remove();
  });
  const lines = createInterface({ input: child.stdout });
  return new Promise((resolve) => lines.on("line", (line) => JSON.parse(line).method === "ready" && resolve(JSON.parse(line).params)));
}

test("a window streams a service's progress chunks in order before the answer, and only when it asks", async () => {
  const { default: WebSocket } = await import("ws");
  const { connectHost, createServiceProxy } = await import("@fuyu/plugin-base/client");
  const ready = await startHostWithStreamer();
  let snapshot = null;
  const connection = connectHost({
    resolve: async () => ready.windows,
    window: "translation",
    open: (url) => new WebSocket(url, { origin: "tauri://localhost" }),
    onSnapshot: (value) => (snapshot = value),
  });
  cleanup.push(() => connection.close());
  assert.ok(await until(() => snapshot?.services?.some((entry) => entry.name === "demo.stream/v1")));
  const stream = createServiceProxy(connection.call).get(streamV1);

  const seen = [];
  const answer = await stream.write({ pieces: ["你", "好", "!"] }, { onProgress: (chunk) => seen.push(chunk.piece) });
  assert.deepEqual(seen, ["你", "好", "!"]);
  assert.deepEqual(answer, { count: 3 });

  assert.deepEqual(await stream.write({ pieces: ["a"] }), { count: 1 });
  await assert.rejects(stream.plain({}, { onProgress: () => assert.fail("plain never streams") }), { code: "unsupported" });

  const raw = [];
  assert.deepEqual(await connection.call("service.call", { service: "demo.stream/v1", method: "plain", params: null, progress: true }, { onProgress: (chunk) => raw.push(chunk) }), { ok: true });
  assert.deepEqual(raw, []);
});
