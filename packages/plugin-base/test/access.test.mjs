import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer, globalAgent } from "node:http";
import { tmpdir } from "node:os";
import { join, sep } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { ACCESS_FILE, AccessRecord, auditing, currentPlugin, plainPath, runAs } from "../src/host/access.mjs";
import { config, until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const SERVICE = `import { defineService } from "@fuyu/plugin-base/services";
export const netV1 = defineService("demo.net/v1", { methods: { ping: true }, events: {} });
`;

const FILES = {
  "service.mjs": SERVICE,
  "a.mjs": `import { netV1 } from "./service.mjs";
export const name = "a";
export function apply(ctx) {
  globalThis.accessTest.client = ctx.services.get(netV1);
}
`,
  "b.mjs": `import { netV1 } from "./service.mjs";
export const name = "b";
export function apply(ctx) {
  ctx.services.provide(netV1, { ping: async () => (await fetch(globalThis.accessTest.url)).status });
}
`,
  "c.mjs": `import http from "node:http";
export const name = "c";
export function apply() {
  globalThis.accessTest.c = new Promise((resolve, reject) => {
    http.get(globalThis.accessTest.url.replace("127.0.0.1", "localhost"), { agent: false }, (res) => {
      res.resume();
      res.on("end", resolve);
    }).on("error", reject);
  });
}
`,
  "d.mjs": `import net from "node:net";
export const name = "d";
export function apply() {
  globalThis.accessTest.d = new Promise((resolve, reject) => {
    const socket = net.connect({ port: globalThis.accessTest.port, host: "localhost" }, () => {
      socket.destroy();
      resolve();
    });
    socket.on("error", reject);
  });
}
`,
};

function names(summary, kind) {
  return summary.kinds[kind].map((entry) => entry.name);
}

test("runAs scopes async work to one plugin and nests", async () => {
  assert.equal(currentPlugin(), null);
  await runAs("outer", async () => {
    await new Promise((resolve) => setTimeout(resolve, 1));
    assert.equal(currentPlugin(), "outer");
    await runAs("inner", async () => {
      await Promise.resolve();
      assert.equal(currentPlugin(), "inner");
    });
    assert.equal(currentPlugin(), "outer");
  });
});

test("the record keeps one book per version, marks what is new, folds busy folders and caps each kind", () => {
  let version = "1.0.0";
  const record = new AccessRecord({ versionOf: () => version, audit: true, home: "/home/me" });
  record.service("p", "timers/v1", "start");
  record.network("p", "https://api.example.com/v1");
  record.file("p", "/home/me/notes.txt", "read");
  version = "1.1.0";
  record.service("p", "timers/v1", "stop");
  record.network("p", "evil.example.net:443");
  record.network("p", "api.example.com");
  for (let i = 0; i < 25; i += 1) record.file("p", `/tmp/many/${i}.log`, "write");
  for (let i = 0; i < 205; i += 1) record.note("p", "programs", `tool-${i}`);
  const summary = record.summary("p", { declaredHost: (host) => host === "api.example.com" });
  assert.equal(summary.version, "1.1.0");
  assert.equal(summary.previousVersion, "1.0.0");
  assert.deepEqual(summary.recording, { services: true, network: true, files: true, programs: true });
  assert.deepEqual(summary.kinds.services.map(({ name, detail, fresh }) => ({ name, detail, fresh })), [{ name: "timers/v1", detail: ["stop"], fresh: false }]);
  const net = Object.fromEntries(summary.kinds.network.map((entry) => [entry.name, entry]));
  assert.equal(net["evil.example.net"].fresh, true);
  assert.equal(net["evil.example.net"].undeclared, true);
  assert.equal(net["api.example.com"].fresh, false);
  assert.equal(net["api.example.com"].undeclared, false);
  assert.deepEqual(names(summary, "files"), [`/tmp/many${sep}`]);
  assert.equal(summary.kinds.files[0].count, 25);
  assert.equal(summary.kinds.files[0].folded, true);
  assert.equal(summary.kinds.programs.length, 200);
  assert.deepEqual(summary.dropped, { programs: 5 });
  version = "1.2.0";
  record.file("p", "/home/me/notes.txt", "read");
  const third = record.summary("p");
  assert.equal(third.previousVersion, "1.1.0");
  assert.deepEqual(names(third, "files"), [`~${sep}notes.txt`]);
  assert.equal(third.kinds.files[0].fresh, true);
});

test("permission channels count only on a Node that has them; an older --permission falls back to the network channels", () => {
  const newer = new Set(["--permission", "--permission-audit"]);
  const older = new Set(["--permission"]);
  assert.equal(auditing(["--permission-audit"], newer), true);
  assert.equal(auditing(["--permission"], newer), true);
  assert.equal(auditing([], newer), false);
  assert.equal(auditing(["--permission"], older), false);
});

test("Windows verbatim paths lose their \\\\?\\ prefix before they are compared or shown", () => {
  assert.equal(plainPath("\\\\?\\C:\\Users\\RUNNER~1\\data\\e\\own.txt"), "C:\\Users\\RUNNER~1\\data\\e\\own.txt");
  assert.equal(plainPath("\\\\?\\UNC\\server\\share\\x.txt"), "\\\\server\\share\\x.txt");
  assert.equal(plainPath("/home/me/x.txt"), "/home/me/x.txt");
  const seen = [];
  const record = new AccessRecord({ versionOf: () => "1.0.0", ignorePath: (_id, path) => (seen.push(path), false), audit: true, home: "C:\\nobody" });
  record.file("p", "\\\\?\\D:\\elsewhere\\x.txt", "read");
  assert.deepEqual(seen, ["D:\\elsewhere\\x.txt"]);
  assert.deepEqual(names(record.summary("p"), "files"), ["D:\\elsewhere\\x.txt"]);
});

test("the record ignores code outside plugins, unknown plugins and paths the host says are the plugin's own", () => {
  const record = new AccessRecord({ versionOf: (id) => (id === "known" ? "1.0.0" : null), ignorePath: (_id, path) => path.startsWith("/own/"), audit: false });
  record.service(null, "timers/v1", "start");
  record.service("host", "timers/v1", "start");
  record.service("stranger", "timers/v1", "start");
  record.file("known", "/own/data.json", "write");
  record.file("known", "/elsewhere/data.json", "read");
  const summary = record.summary("known");
  assert.deepEqual(names(summary, "services"), []);
  assert.deepEqual(names(summary, "files"), ["/elsewhere/data.json"]);
  assert.equal(summary.recording.files, false);
  assert.equal(record.summary("stranger").version, null);
});

test("the record survives a save and a load, keeping at most two versions", () => {
  const dir = mkdtempSync(join(tmpdir(), "plugin-access-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, ACCESS_FILE);
  let version = "1.0.0";
  const record = new AccessRecord({ file, versionOf: () => version, audit: true, saveAfterMs: 60_000 });
  record.network("p", "one.example.com");
  version = "2.0.0";
  record.network("p", "two.example.com");
  version = "3.0.0";
  record.network("p", "three.example.com");
  record.save();
  const saved = JSON.parse(readFileSync(file, "utf8"));
  assert.deepEqual(saved.plugins.p.map((book) => book.version), ["3.0.0", "2.0.0"]);
  const again = new AccessRecord({ file, versionOf: () => "3.0.0", audit: true }).load();
  const summary = again.summary("p");
  assert.deepEqual(names(summary, "network"), ["three.example.com"]);
  assert.equal(summary.previousVersion, "2.0.0");
  assert.equal(summary.kinds.network[0].fresh, true);
  writeFileSync(file, "{ not json");
  assert.equal(new AccessRecord({ file, versionOf: () => "1.0.0" }).load().summary("p").version, null);
});

test("the host records services by caller and network by the plugin that really connected", async () => {
  const server = createServer((_req, res) => {
    res.setHeader("Connection", "close");
    res.end("ok");
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  cleanup.push(() => new Promise((resolve) => {
    globalAgent.destroy();
    server.closeAllConnections?.();
    server.close(() => resolve());
  }));
  const { port } = server.address();
  globalThis.accessTest = { port, url: `http://127.0.0.1:${port}/` };
  const ids = ["a", "b", "c", "d"];
  const space = workspace({ ...FILES, "plugins.yml": config(ids.map((id) => ({ id, name: `./${id}.mjs` }))) });
  cleanup.push(space.remove);
  const host = await startHost({ dir: space.dir, accessSaveMs: 60_000 });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.equal(await globalThis.accessTest.client.ping(), 200);
  await Promise.all([globalThis.accessTest.c, globalThis.accessTest.d]);
  await until(() => names(host.access("d"), "network").includes("localhost"));
  const a = host.access("a");
  assert.deepEqual(a.kinds.services.map(({ name, detail }) => ({ name, detail })), [{ name: "demo.net/v1", detail: ["ping"] }]);
  assert.deepEqual(names(a, "network"), []);
  const b = host.access("b");
  assert.deepEqual(names(b, "network"), ["127.0.0.1"]);
  assert.equal(b.kinds.network[0].ip, true);
  assert.deepEqual(names(b, "services"), []);
  assert.ok(names(host.access("c"), "network").includes("localhost"));
  assert.equal(host.access("c").recording.files, false);
  await host.stop();
  const saved = JSON.parse(readFileSync(join(space.dir, ACCESS_FILE), "utf8"));
  assert.deepEqual(Object.keys(saved.plugins).sort(), ["a", "b", "c", "d"]);
});

const AUDIT = process.allowedNodeEnvironmentFlags.has("--permission-audit");

function child(dir, mode, env) {
  const script = fileURLToPath(new URL("./access-child.mjs", import.meta.url));
  const proc = spawn(process.execPath, ["--permission-audit", script, dir, mode], {
    env: { ...process.env, ...env },
    stdio: ["pipe", "pipe", "pipe"],
    windowsHide: true,
  });
  let stderr = "";
  proc.stderr.setEncoding("utf8");
  proc.stderr.on("data", (chunk) => {
    stderr += chunk;
  });
  const lines = createInterface({ input: proc.stdout });
  const closed = new Promise((resolve) => {
    proc.once("close", resolve);
    proc.once("error", resolve);
  });
  const stop = async () => {
    lines.close();
    proc.stdin?.end();
    proc.stdin?.destroy();
    if (proc.exitCode === null && proc.signalCode === null) proc.kill("SIGKILL");
    proc.stdout?.destroy();
    proc.stderr?.destroy();
    await closed;
  };
  cleanup.push(stop);
  const first = new Promise((resolve, reject) => {
    lines.once("line", (line) => {
      lines.close();
      resolve(JSON.parse(line));
    });
    proc.once("error", reject);
    proc.once("exit", (code) => reject(new Error(`the child exited with ${code} before it answered${stderr ? `: ${stderr.trim()}` : ""}`)));
  });
  return { proc, first, closed, stop };
}

test("with --permission-audit the host records files outside the plugin's folders and programs, and the record outlives a killed host", { skip: !AUDIT && "this Node has no --permission-audit" }, async () => {
  const outsideDir = mkdtempSync(join(tmpdir(), "plugin-access-outside-"));
  cleanup.push(() => rmSync(outsideDir, { recursive: true, force: true }));
  const outside = join(outsideDir, "outside.txt");
  writeFileSync(outside, "secret");
  const space = workspace({
    "plugins.yml": config([{ id: "e", name: "./e.mjs" }]),
    "e.mjs": `import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
export const name = "e";
export function apply(ctx) {
  if (process.argv[3] !== "run") return;
  globalThis.accessDone = (async () => {
    await new Promise((resolve) => setTimeout(resolve, 5));
    readFileSync(process.env.ACCESS_OUTSIDE);
    mkdirSync(ctx.dataDir, { recursive: true });
    writeFileSync(join(ctx.dataDir, "own.txt"), "mine");
    execFileSync(process.execPath, ["-e", "0"], { stdio: "ignore", windowsHide: true });
  })();
}
`,
  });
  cleanup.push(space.remove);
  const running = child(space.dir, "run", { ACCESS_OUTSIDE: outside });
  const live = await running.first;
  await running.stop();
  assert.deepEqual(live.recording, { services: true, network: true, files: true, programs: true });
  assert.equal(live.kinds.files.length, 1, JSON.stringify(live.kinds.files));
  assert.ok(live.kinds.files[0].name.endsWith("outside.txt"));
  assert.deepEqual(live.kinds.files[0].detail, ["read"]);
  assert.ok(live.kinds.programs.some((entry) => entry.name.includes("node")), JSON.stringify(live.kinds.programs));
  const reread = child(space.dir, "report", {});
  const after = await reread.first;
  await reread.closed;
  assert.deepEqual(names(after, "files"), names(live, "files"));
  assert.deepEqual(names(after, "programs"), names(live, "programs"));
});
