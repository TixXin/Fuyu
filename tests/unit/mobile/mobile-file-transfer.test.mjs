import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createIdentity, decodePairing, MobileClient } from "../../../packages/mobile-client/src/index.mjs";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { fileShelfV1 } from "../../../packages/plugin-services/src/index.mjs";
import { CHUNK_BYTES, DIRECT_FILE_BYTES, IDLE_MS, RELAY_FILE_BYTES, RELAY_PACE_MS, ShelfTransfers, freePath, safeName } from "../../../plugins/v3/official/mobile-bridge/src/shelfTransfer.ts";
import { fetchFile, sendFile, sizeText, transferErrorKey } from "../../../src/mobile/src/core/fileTransfer.ts";
import { TransferQueue } from "../../../src/mobile/src/core/transferQueue.ts";
import { fakeRust, freePort, until, writeGrantsBuiltin } from "./surface-harness.mjs";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/mobile-bridge", import.meta.url));
const ID = "@fuyu/mobile-bridge";
const SHELF = "builtin:file-shelf";
const scratch = mkdtempSync(join(tmpdir(), "fuyu-mobile-files-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function fakeShelf(dir) {
  const items = [];
  const entry = (path, extra = {}) => ({ id: `f${items.length + 1}`, path, name: basename(path), isDir: false, size: 0, addedAt: 1, pinned: false, missing: false, unreachable: false, ...extra });
  return {
    items,
    put(path, extra) {
      const item = entry(path, extra);
      items.push(item);
      return item;
    },
    service: {
      list: async () => ({ items }),
      add: async ({ paths }) => {
        for (const path of paths) items.push(entry(path, { size: readFileSync(path).length }));
        return { items };
      },
      drag: async () => ({ dropped: false }),
    },
    dir,
  };
}

function memorySource(name, bytes) {
  return { name, bytes: bytes.length, read: async (offset, length) => bytes.subarray(offset, offset + length) };
}

function memorySink() {
  const parts = [];
  let state = "open";
  return {
    parts,
    state: () => state,
    open: async () => ({
      write: async (data) => void parts.push(Buffer.from(data)),
      finish: async () => ((state = "done"), "memory://done"),
      abort: () => void (state = "aborted"),
    }),
  };
}

test("phones put files on the shelf and fetch them back in chunks, by level, with cancel", async () => {
  const packed = await pack(PLUGIN_DIR, { official: true, allowExperimental: false, outDir: join(scratch, "built"), packDir: join(scratch, "packed") });
  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });
  const builtinsDir = join(scratch, "builtins");
  writeGrantsBuiltin(builtinsDir);
  const port = await freePort();
  const rust = fakeRust();
  const shelf = fakeShelf(scratch);
  const host = await startHost({ dir: hostDir, builtins: builtinsDir, appVersion: "0.5.0", locale: "en", rpc: rust.rpc });
  try {
    host.ctx.services.provide(fileShelfV1, shelf.service);
    await host.settle();
    assert.ok(await until(() => host.status().find((entry) => entry.id === ID)?.state === "running"));
    const call = (method, params) => host.ctx.clients.call(ID, method, params);
    assert.equal((await call("setConfig", { enabled: true, port, discoverable: false })).running, true);
    const code = decodePairing((await call("startPairing")).pairing.code);
    const phone = new MobileClient({ identity: await createIdentity(), deviceId: "phone-files", deviceName: "Cy's phone", desktop: code.desktop });
    await phone.connect([{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }], { pairingToken: code.token });
    const files = (method, params) => phone.request("surfaces.call", { plugin: SHELF, surface: "files", method, params });
    const received = join(hostDir, "data", ID, "received");

    const listed = (await phone.request("surfaces.list")).surfaces.find((item) => item.plugin === SHELF);
    assert.deepEqual(Object.fromEntries(listed.methods.map(({ name, level }) => [name, level])), { list: "read", put: "write", putChunk: "write", putDone: "write", putCancel: "write", fetch: "read", fetchChunk: "read", fetchDone: "read" });

    const photo = randomBytes(CHUNK_BYTES * 3 + 1234);
    await assert.rejects(sendFile(files, memorySource("photo.jpg", photo)), (error) => error.code === "NOT_GRANTED", "nothing is granted yet");
    await assert.rejects(files("putChunk", { upload: "nope", index: 0, data: "AA" }), (error) => error.code === "NOT_GRANTED", "chunks check the grant too");
    await assert.rejects(files("fetch", { id: "f1" }), (error) => error.code === "NOT_GRANTED");

    rust.grant(SHELF, { read: true });
    assert.ok(await until(async () => (await phone.request("surfaces.list")).surfaces.find((item) => item.plugin === SHELF).allowed.read));
    assert.deepEqual(await files("list"), { items: [], maxBytes: DIRECT_FILE_BYTES });
    await assert.rejects(sendFile(files, memorySource("photo.jpg", photo)), (error) => error.code === "NOT_GRANTED", "read does not open put");

    rust.grant(SHELF, { read: true, write: true });
    assert.ok(await until(async () => (await phone.request("surfaces.list")).surfaces.find((item) => item.plugin === SHELF).allowed.write));
    const progress = [];
    const sent = await sendFile(files, memorySource("../../photo.jpg", photo), { onProgress: (done, total) => progress.push([done, total]) });
    assert.equal(sent.name, "photo.jpg", "the name loses any folder part");
    assert.equal(sent.size, photo.length);
    assert.deepEqual(progress.map(([done]) => done), [CHUNK_BYTES, CHUNK_BYTES * 2, CHUNK_BYTES * 3, photo.length]);
    assert.ok(readFileSync(join(received, "photo.jpg")).equals(photo), "the file lands in the plugin's received folder");
    assert.deepEqual(shelf.items.map((item) => item.path), [join(received, "photo.jpg")]);
    const second = await sendFile(files, memorySource("photo.jpg", randomBytes(10)));
    assert.equal(second.name, "photo (2).jpg", "a second file with the same name does not overwrite the first");
    assert.equal((await sendFile(files, memorySource("empty.txt", new Uint8Array(0)))).size, 0);
    const puts = rust.audit.filter((entry) => entry.pluginId === SHELF);
    assert.deepEqual(puts.filter((entry) => entry.outcome === "succeeded").map((entry) => entry.method), ["put", "put", "put"], "one audit entry per file, none per chunk");
    assert.deepEqual(puts.filter((entry) => entry.outcome === "denied").map((entry) => entry.method), ["put", "put"], "refused puts are logged too");

    const start = await files("put", { name: "a.bin", bytes: CHUNK_BYTES + 5 });
    await assert.rejects(files("putChunk", { upload: start.upload, index: 1, data: "AA" }), (error) => error.code === "BAD_PARAMS", "chunks go in order");
    await assert.rejects(files("putChunk", { upload: start.upload, index: 0, data: Buffer.alloc(10).toString("base64url") }), (error) => error.code === "BAD_PARAMS", "a short chunk is refused");
    await assert.rejects(files("putDone", { upload: start.upload }), (error) => error.code === "BAD_PARAMS", "an unfinished file is not put on the shelf");
    await files("putCancel", { upload: start.upload });

    await assert.rejects(files("put", { name: "movie.mov", bytes: DIRECT_FILE_BYTES + 1 }), (error) => error.code === "TOO_LARGE" && transferErrorKey(error.code) === "filesTooLarge");

    const abort = { aborted: false };
    const big = randomBytes(CHUNK_BYTES * 4);
    const cancelled = sendFile(files, memorySource("half.bin", big), { abort, onProgress: (done) => done >= CHUNK_BYTES * 2 && (abort.aborted = true) });
    await assert.rejects(cancelled, (error) => error.code === "CANCELLED");
    assert.ok(await until(() => !readdirSync(received).some((name) => name.startsWith(".part-"))), "a cancelled upload leaves nothing behind");
    assert.ok(!existsSync(join(received, "half.bin")));
    assert.equal(shelf.items.length, 3);

    const report = join(scratch, "report.pdf");
    const body = randomBytes(CHUNK_BYTES * 2 + 77);
    writeFileSync(report, body);
    const onShelf = shelf.put(report, { size: body.length });
    const sink = memorySink();
    const fetched = await fetchFile(files, onShelf.id, sink.open);
    assert.deepEqual([fetched.name, fetched.bytes, sink.state()], ["report.pdf", body.length, "done"]);
    assert.ok(Buffer.concat(sink.parts).equals(body), "the fetched file matches the computer's copy");

    const stopped = memorySink();
    const stop = { aborted: false };
    await assert.rejects(fetchFile(files, onShelf.id, stopped.open, { abort: stop, onProgress: () => (stop.aborted = true) }), (error) => error.code === "CANCELLED");
    assert.equal(stopped.state(), "aborted");

    const folder = shelf.put(join(scratch, "built"), { isDir: true });
    await assert.rejects(files("fetch", { id: folder.id }), (error) => error.code === "IS_FOLDER");
    const gone = shelf.put(join(scratch, "nowhere.txt"));
    await assert.rejects(files("fetch", { id: gone.id }), (error) => error.code === "NOT_FOUND");
    await assert.rejects(files("fetch", { id: "f999" }), (error) => error.code === "NOT_FOUND");

    const open = await files("put", { name: "late.bin", bytes: 10 });
    assert.deepEqual(await phone.request("surfaces.revoke", { plugin: SHELF, level: "write" }), { allowed: { read: true, write: false, control: false } });
    await assert.rejects(files("putChunk", { upload: open.upload, index: 0, data: Buffer.alloc(10).toString("base64url") }), (error) => error.code === "NOT_GRANTED", "turning write off stops an upload halfway");

    phone.close();
    await call("setConfig", { enabled: false });
  } finally {
    await host.stop();
  }
});

test("the relay gets a smaller cap and a pace, transfers are per phone, and idle ones expire", async () => {
  const dir = join(scratch, "unit");
  const notices = [];
  const shelf = fakeShelf(dir);
  let clock = 1000;
  const transfers = new ShelfTransfers(dir, shelf.service, { receiving: (id, device, name, progress) => notices.push(["receiving", device, name, progress]), received: (id, device, name) => notices.push(["received", device, name]), dropped: () => notices.push(["dropped"]) }, () => clock);
  const relay = { deviceId: "p1", link: "relay", name: "Cy" };
  const lan = { deviceId: "p1", link: "lan", name: "Cy" };
  const other = { deviceId: "p2", link: "lan", name: "Bo" };

  assert.throws(() => transfers.put({ name: "big.jpg", bytes: RELAY_FILE_BYTES + 1 }, relay), (error) => error.code === "TOO_LARGE");
  assert.throws(() => transfers.put({ name: "big.jpg", bytes: RELAY_FILE_BYTES + 1 }, { ...relay, link: null }), (error) => error.code === "TOO_LARGE", "an unknown link counts as the relay");
  const small = transfers.put({ name: "small.jpg", bytes: 10 }, relay);
  assert.equal(small.paceMs, RELAY_PACE_MS);
  assert.equal(transfers.put({ name: "x", bytes: 1 }, lan).paceMs, 0);
  assert.throws(() => transfers.putChunk({ upload: small.upload, index: 0, data: Buffer.alloc(10).toString("base64url") }, other), (error) => error.code === "NOT_FOUND", "another phone cannot write into it");
  const wide = transfers.put({ name: "wide.bin", bytes: RELAY_FILE_BYTES + 1 }, lan);
  assert.throws(() => transfers.putChunk({ upload: wide.upload, index: 0, data: "AA" }, relay), (error) => error.code === "TOO_LARGE", "moving to the relay halfway is refused");
  transfers.put({ name: "y", bytes: 1 }, lan);
  assert.throws(() => transfers.put({ name: "z", bytes: 1 }, lan), (error) => error.code === "BUSY");
  assert.equal(transfers.put({ name: "z", bytes: 1 }, other).chunks, 1, "the limit is per phone");

  const chunk = transfers.putChunk({ upload: small.upload, index: 0, data: Buffer.alloc(10, 7).toString("base64url") }, relay);
  assert.deepEqual(chunk, { received: 10, paceMs: RELAY_PACE_MS });
  assert.equal((await transfers.putDone({ upload: small.upload }, relay)).item.name, "small.jpg");
  assert.deepEqual(notices.filter(([kind]) => kind !== "dropped").map(([kind, device, name, progress]) => [kind, device, name, progress]), [["receiving", "Cy", "small.jpg", 0], ["receiving", "Cy", "x", 0], ["receiving", "Cy", "wide.bin", 0], ["receiving", "Cy", "y", 0], ["receiving", "Bo", "z", 0], ["receiving", "Cy", "small.jpg", 1], ["received", "Cy", "small.jpg", undefined]]);

  clock += IDLE_MS + 1;
  transfers.sweep();
  assert.equal(transfers.uploads.size, 0, "idle uploads expire");
  assert.ok(!readdirSync(dir).some((name) => name.startsWith(".part-")));

  assert.equal(safeName("C:\\Users\\ann\\con.txt"), "_con.txt");
  assert.equal(safeName("..."), "file");
  assert.equal(safeName(`${"a".repeat(200)}.jpeg`).length, 120);
  assert.ok(safeName(`${"a".repeat(200)}.jpeg`).endsWith(".jpeg"));
  assert.equal(freePath("d", "a.txt", (path) => path === join("d", "a.txt") || path === join("d", "a (2).txt")), join("d", "a (3).txt"));
  transfers.stop();
});

test("the phone runs one transfer at a time, can drop a waiting one, and keeps the error code", async () => {
  const order = [];
  let release;
  const gate = new Promise((resolve) => (release = resolve));
  const call = async (method, params) => {
    order.push(method === "put" ? `put:${params.name}` : method);
    if (method === "put" && params.name === "first") await gate;
    if (method === "put" && params.name === "third") throw Object.assign(new Error("big"), { code: "TOO_LARGE" });
    if (method === "put") return { upload: params.name, chunkBytes: 4, chunks: Math.ceil(params.bytes / 4), paceMs: 0 };
    if (method === "putDone") return { item: { id: "x", name: params.upload, size: 1 } };
    return {};
  };
  const queue = new TransferQueue(() => call, async () => memorySink().open());
  const first = queue.send(memorySource("first", new Uint8Array(6)));
  const second = queue.send(memorySource("second", new Uint8Array(2)));
  const third = queue.send(memorySource("third", new Uint8Array(2)));
  assert.deepEqual(queue.snapshot().map((job) => job.state), ["running", "queued", "queued"]);
  queue.cancel(second);
  release();
  assert.ok(await until(() => queue.snapshot().every((job) => job.state !== "running" && job.state !== "queued")));
  assert.deepEqual(queue.snapshot().map((job) => [job.id, job.state, job.error]), [[first, "done", null], [second, "cancelled", null], [third, "failed", "TOO_LARGE"]]);
  assert.ok(!order.includes("put:second"), "a cancelled job never starts");
  queue.clearFinished();
  assert.deepEqual(queue.snapshot(), []);
  assert.equal(sizeText(3 * 1024 * 1024, "en"), "3 MB");
  assert.equal(sizeText(1536, "zh"), "1.5 KB");
  assert.equal(transferErrorKey("NO_LINK"), "filesOffline");
});
