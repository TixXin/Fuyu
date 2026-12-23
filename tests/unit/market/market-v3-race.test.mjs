import assert from "node:assert/strict";
import { test } from "node:test";
import { DIRECT, MIRROR_PREFIXES, createMarketDownloader } from "../../../src/desktop/ui/features/updater/host/marketSources.mjs";
import { CLAIM_BYTES } from "../../../src/desktop/ui/features/updater/host/sourceRace.mjs";

const URL_A = "https://raw.githubusercontent.com/someone/market/main/a";
const [FIRST] = MIRROR_PREFIXES;
const FIRST_NAME = FIRST.replace(/^https:\/\//, "").replace(/\/$/, "");
const SILENT = 30;

const never = (signal) => new Promise((_, reject) => signal.addEventListener("abort", () => reject(new Error("aborted")), { once: true }));
const isMirror = (target) => target.startsWith(FIRST);

function streamed(chunks, signal, thenHang = false) {
  return new Response(new ReadableStream({
    async start(controller) {
      signal.addEventListener("abort", () => controller.error(new Error("aborted")), { once: true });
      for (const chunk of chunks) controller.enqueue(chunk);
      if (!thenHang) controller.close();
    },
  }));
}

test("a file and its signature are never mixed from two sources", async () => {
  const asked = [];
  const downloader = createMarketDownloader({
    silentMs: SILENT,
    fetchImpl: async (target, { signal }) => {
      asked.push(target);
      if (isMirror(target)) return new Response(target.endsWith(".sig") ? "mirror sig" : "mirror text");
      return target.endsWith(".sig") ? new Response("direct sig") : never(signal);
    },
  });
  const got = await downloader.run(URL_A, async (source) => {
    const [text, sig] = await Promise.all([source.get(URL_A, { timeoutMs: 5000 }), source.get(`${URL_A}.sig`, { timeoutMs: 5000 })]);
    return [text.text, sig.text];
  });
  assert.deepEqual(got, ["mirror text", "mirror sig"]);
  assert.equal(downloader.last().name, FIRST_NAME);
  assert.equal(asked.length, 4);
});

test("a large file is taken from one source at a time and reports one progress", async () => {
  const big = new Uint8Array(CLAIM_BYTES + 1).fill(7);
  const progress = [];
  let directAborted = false;
  const downloader = createMarketDownloader({
    silentMs: SILENT,
    fetchImpl: async (target, { signal }) => {
      if (isMirror(target)) return streamed([big, big], signal);
      signal.addEventListener("abort", () => { directAborted = true; });
      return streamed([big.slice(0, 10)], signal, true);
    },
  });
  const res = await downloader.run(URL_A, (source) => source.get(URL_A, { timeoutMs: 5000, as: "bytes", onProgress: (received) => progress.push(received) }), "pkg", { exclusive: true });
  assert.equal(res.bytes.length, big.length * 2);
  assert.equal(directAborted, true);
  assert.deepEqual(progress, [0, big.length, big.length * 2]);
});

test("a fixed source or mirrors switched off never start a second request on silence", async () => {
  for (const policy of [{ enabled: true, mode: "fixed", fixedId: FIRST_NAME }, { enabled: false }]) {
    const asked = [];
    const downloader = createMarketDownloader({
      silentMs: SILENT,
      policy,
      fetchImpl: async (target) => {
        asked.push(target);
        await new Promise((resolve) => setTimeout(resolve, SILENT * 4));
        return new Response("ok");
      },
    });
    assert.equal((await downloader.run(URL_A, (source) => source.get(URL_A, { timeoutMs: 5000 }))).text, "ok");
    assert.equal(asked.length, 1);
  }
});

test("many images wait for one probe and then use the source that answered", async () => {
  const asked = [];
  const downloader = createMarketDownloader({
    silentMs: SILENT,
    fetchImpl: async (target, { signal }) => {
      asked.push(target);
      return isMirror(target) ? new Response("png") : never(signal);
    },
  });
  const images = Array.from({ length: 12 }, (_, index) => `${URL_A}-${index}.png`);
  await Promise.all(images.map((url) => downloader.run(url, (source) => source.get(url, { timeoutMs: 5000 }), "the image", { scout: true })));
  assert.equal(asked.filter((target) => !isMirror(target)).length, 1);
  assert.equal(asked.filter(isMirror).length, images.length);
});

test("when the probe reaches no source the waiting images stop too", async () => {
  let asked = 0;
  const downloader = createMarketDownloader({
    silentMs: SILENT,
    fetchImpl: async () => {
      asked += 1;
      throw new Error("offline");
    },
  });
  const urls = Array.from({ length: 10 }, (_, index) => `${URL_A}-${index}.png`);
  const settled = await Promise.allSettled(urls.map((url) => downloader.run(url, (source) => source.get(url, { timeoutMs: 5000 }), "the image", { scout: true })));
  assert.ok(settled.every((item) => item.status === "rejected" && item.reason.code === "network"));
  assert.equal(asked, 1 + MIRROR_PREFIXES.length);
});

test("one image that fails its check does not stop the others", async () => {
  const downloader = createMarketDownloader({ silentMs: SILENT, fetchImpl: async () => new Response("png") });
  const bad = downloader.run(`${URL_A}-bad`, async () => {
    throw Object.assign(new Error("mismatch"), { code: "bad-sha256" });
  }, "the image", { scout: true });
  const good = downloader.run(`${URL_A}-good`, (source) => source.get(`${URL_A}-good`, { timeoutMs: 5000 }), "the image", { scout: true });
  await assert.rejects(bad, (error) => error.code === "bad-sha256");
  assert.equal((await good).text, "png");
});

test("a mirror that beats a direct source still sending data does not become the preferred one", async () => {
  const asked = [];
  let slow = true;
  const downloader = createMarketDownloader({
    silentMs: 200,
    fetchImpl: async (target, { signal }) => {
      asked.push(target);
      if (isMirror(target)) {
        await new Promise((resolve) => setTimeout(resolve, 60));
        return new Response("mirror");
      }
      if (!slow) return new Response("direct");
      await new Promise((resolve) => setTimeout(resolve, 220));
      return streamed([new Uint8Array(1)], signal, true);
    },
  });
  assert.equal((await downloader.run(URL_A, (source) => source.get(URL_A, { timeoutMs: 5000 }))).text, "mirror");
  slow = false;
  asked.length = 0;
  assert.equal((await downloader.run(URL_A, (source) => source.get(URL_A, { timeoutMs: 5000 }))).text, "direct");
  assert.deepEqual(asked, [URL_A]);
});

const OTHER_HOST = "https://images.example/";

test("an image every source refuses does not stop the images after it", async () => {
  for (const status of [403, 429]) {
    const downloader = createMarketDownloader({
      silentMs: SILENT,
      fetchImpl: async (target) => (target.includes("refused") ? new Response("", { status }) : new Response("png")),
    });
    const load = (url) => downloader.run(url, (source) => source.get(url, { timeoutMs: 5000 }), "the image", { scout: true });
    const [refused, ...others] = await Promise.allSettled(["refused", "one", "two"].map((name) => load(`${URL_A}-${name}.png`)));
    assert.equal(refused.reason?.code, "network");
    assert.deepEqual(others.map((item) => item.value?.text), ["png", "png"]);
  }
});

test("an image from another site neither holds up nor stops the GitHub images", async () => {
  let started = 0;
  const downloader = createMarketDownloader({
    silentMs: SILENT,
    fetchImpl: async (target, { signal }) => {
      if (!target.startsWith(OTHER_HOST)) return new Response("png");
      started += 1;
      return never(signal);
    },
  });
  const load = (url, timeoutMs) => downloader.run(url, (source) => source.get(url, { timeoutMs }), "the image", { scout: true, singleSourceRetries: 0 });
  const elsewhere = ["a", "b"].map((name) => load(`${OTHER_HOST}${name}.png`, 300));
  const github = await Promise.all(["one", "two", "three"].map((name) => load(`${URL_A}-${name}.png`, 5000)));
  assert.deepEqual(github.map((item) => item.text), ["png", "png", "png"]);
  assert.equal(started, 2);
  assert.ok((await Promise.allSettled(elsewhere)).every((item) => item.status === "rejected"));
});

test("when the signature fails, the same source's request for the file stops too", async () => {
  const stopped = [];
  const downloader = createMarketDownloader({
    silentMs: SILENT,
    fetchImpl: async (target, { signal }) => {
      if (isMirror(target)) return new Response("mirror");
      if (target.endsWith(".sig")) return new Response("", { status: 503 });
      signal.addEventListener("abort", () => stopped.push(target));
      return never(signal);
    },
  });
  await downloader.run(URL_A, async (source) => {
    const [text] = await Promise.all([source.get(URL_A, { timeoutMs: 5000 }), source.get(`${URL_A}.sig`, { timeoutMs: 5000 })]);
    return text;
  });
  assert.deepEqual(stopped, [URL_A]);
});

test("a slow mirror gives way and the direct source carries on from what is already here", async () => {
  const whole = Buffer.from(Uint8Array.from({ length: CLAIM_BYTES * 4 }, (_, at) => (at * 7) % 251));
  for (const { ranges, spoiled } of [{ ranges: true, spoiled: false }, { ranges: false, spoiled: false }, { ranges: true, spoiled: true }, { ranges: false, spoiled: true }]) {
    const asked = [];
    const progress = [];
    let stopped = false;
    const had = whole.subarray(0, CLAIM_BYTES * 2);
    const downloader = createMarketDownloader({
      silentMs: SILENT,
      pace: { watchMs: 100, patientMs: 400 },
      fetchImpl: async (target, { signal, headers }) => {
        asked.push([isMirror(target) ? "mirror" : "direct", headers?.Range ?? null]);
        if (isMirror(target)) {
          signal.addEventListener("abort", () => { stopped = true; });
          const start = Buffer.from(had);
          if (spoiled) start[10] ^= 0xff;
          return streamed([start], signal, true);
        }
        if (asked.length === 1) return never(signal);
        if (!headers?.Range || !ranges) return new Response(whole);
        const from = Number.parseInt(headers.Range.slice("bytes=".length), 10);
        return new Response(whole.subarray(from), { status: 206, headers: { "Content-Range": `bytes ${from}-${whole.length - 1}/${whole.length}` } });
      },
    });
    const bytes = await downloader.run(URL_A, async (source) => {
      const res = await source.get(URL_A, { timeoutMs: 5000, as: "bytes", onProgress: (received) => progress.push(received) });
      if (!res.bytes.equals(whole)) throw Object.assign(new Error("mismatch"), { code: "bad-sha256" });
      return res.bytes;
    }, "pkg", { exclusive: true });
    const label = JSON.stringify({ ranges, spoiled });
    assert.ok(bytes.equals(whole), label);
    assert.equal(stopped, true, label);
    assert.deepEqual(asked, [["direct", null], ["mirror", null], ["direct", `bytes=${had.length}-`], ...(spoiled ? [["direct", null]] : [])], label);
    assert.equal(downloader.last().name, DIRECT, label);
    if (!spoiled) assert.deepEqual(progress, [...progress].sort((a, b) => a - b), label);
  }
});

test("a server that cannot carry on is asked for the whole file", async () => {
  const whole = Buffer.alloc(CLAIM_BYTES * 2, 5);
  for (const status of [206, 416]) {
    const asked = [];
    const downloader = createMarketDownloader({
      silentMs: SILENT,
      pace: { watchMs: 100, patientMs: 400 },
      fetchImpl: async (target, { signal, headers }) => {
        asked.push(headers?.Range ?? null);
        if (asked.length === 1) return streamed([whole.subarray(0, CLAIM_BYTES + 1)], signal, true);
        if (headers?.Range) return new Response(status === 206 ? "elsewhere" : "", { status, headers: { "Content-Range": "bytes 0-8/9" } });
        return new Response(whole);
      },
    });
    const res = await downloader.run(URL_A, (source) => source.get(URL_A, { timeoutMs: 5000, as: "bytes" }), "pkg", { exclusive: true });
    assert.ok(res.bytes.equals(whole));
    assert.deepEqual(asked, [null, `bytes=${CLAIM_BYTES + 1}-`, null]);
  }
});
