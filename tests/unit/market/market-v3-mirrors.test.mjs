import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { PACKAGES_SUBDIR } from "../../../packages/plugin-cli/src/installer.mjs";
import { join } from "node:path";
import { test } from "node:test";
import { DIRECT, DOWNLOAD_STAGES, MIRROR_PREFIXES, createMarketDownloader, expectedContentLength, sourcesFor } from "../../../src/desktop/ui/features/updater/host/marketSources.mjs";
import { readState } from "../../../src/desktop/ui/features/updater/host/marketStore.mjs";
import { binRes, createMarketWorld, textRes } from "./market-v3-fixtures.mjs";

const INDEX = "https://raw.githubusercontent.com/someone/market/main/index.v3.json";
const REVOKED = "https://raw.githubusercontent.com/someone/market/main/revoked.v3.json";
const PACKAGES = "https://github.com/someone/market/releases/download/packages/";
const [FIRST, SECOND] = MIRROR_PREFIXES;
const FIRST_NAME = FIRST.replace(/^https:\/\//, "").replace(/\/$/, "");
const SECOND_NAME = SECOND.replace(/^https:\/\//, "").replace(/\/$/, "");
const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 4, 5, 6]);
const sha = (buf) => createHash("sha256").update(buf).digest("hex");

function githubWorld(prefix) {
  const world = createMarketWorld(prefix, { indexUrl: INDEX, revokedUrl: REVOKED, packageBase: PACKAGES });
  const copyTo = (mirror, url) => world.routes.set(`${mirror}${url}`, world.routes.get(url));
  const down = (url) => world.routes.set(url, () => textRes("", 503));
  const signed = [INDEX, `${INDEX}.sig`, REVOKED, `${REVOKED}.sig`];
  return { world, copyTo, down, signed };
}

test("the market covers the shipped update mirrors and shares the expanded mirror list", () => {
  const config = JSON.parse(readFileSync(new URL("../../../src/desktop/tauri/tauri.conf.json", import.meta.url), "utf8"));
  const endpoints = config.plugins.updater.endpoints.filter((url) => !url.startsWith("https://fuyu.tix.xin/"));
  const pool = sourcesFor(endpoints[0]).map((source) => `${source.prefix}${endpoints[0]}`);
  for (const shipped of endpoints) assert.ok(pool.includes(shipped), `missing shipped endpoint ${shipped}`);
  assert.deepEqual(sourcesFor(INDEX).map((source) => source.name), [DIRECT, "gh-proxy.org", "gh-proxy.com", "hk.gh-proxy.org", "ghproxy.net", "ghfast.top"]);
  assert.equal(sourcesFor(`${PACKAGES}clock-1.0.0.fuyu`).length, 6);
  assert.equal(sourcesFor("https://market.example/github.com/index.json").length, 1);
  assert.equal(sourcesFor("http://github.com/someone/market").length, 1);
  assert.equal(sourcesFor("https://api.github.com/repos/someone/market").length, 1);
});

test("with GitHub unreachable the catalog, the revocation list and a package come through the first mirror", async () => {
  const { world, copyTo, down, signed } = githubWorld("fuyu-mirror-first-");
  try {
    const entry = world.version({ version: "1.0.0" });
    world.putIndex(1, [{ name: "@someone/clock", versions: [entry] }]);
    world.putRevoked(1, []);
    for (const url of [...signed, entry.url]) {
      copyTo(FIRST, url);
      down(url);
    }
    const snapshot = await world.market.refresh();
    assert.deepEqual(snapshot.plugins.map((plugin) => plugin.name), ["@someone/clock"]);
    assert.equal(snapshot.revocationWarning, null);
    assert.deepEqual(snapshot.lastSource, { name: FIRST_NAME, at: world.clock.now });
    assert.deepEqual(readState(world.dataDir).lastSource, { name: FIRST_NAME, at: world.clock.now });

    const installed = await world.market.installMarket({ name: "@someone/clock" });
    assert.equal(installed.version, "1.0.0");
    assert.equal(installed.sha256, entry.sha256);
  } finally {
    world.cleanup();
  }
});

test("a mirror that serves a tampered catalog or package is skipped for the next source", async () => {
  const { world, copyTo, down, signed } = githubWorld("fuyu-mirror-tampered-");
  try {
    const entry = world.version({ version: "1.0.0" });
    world.putIndex(1, [{ name: "@someone/clock", versions: [entry] }]);
    world.putRevoked(1, []);
    for (const url of [...signed, entry.url]) {
      copyTo(SECOND, url);
      copyTo(FIRST, url);
      down(url);
    }
    world.routes.set(`${FIRST}${INDEX}`, () => textRes(JSON.stringify({ format: 3, serial: 9, plugins: [] })));
    world.routes.set(`${FIRST}${entry.url}`, () => binRes(Buffer.from("not the package")));

    const snapshot = await world.market.refresh();
    assert.deepEqual(snapshot.plugins.map((plugin) => plugin.name), ["@someone/clock"]);
    assert.equal(snapshot.lastSource.name, SECOND_NAME);

    world.clock.now += 60 * 60 * 1000;
    const installed = await world.market.installMarket({ name: "@someone/clock" });
    assert.equal(installed.sha256, entry.sha256);
    assert.equal((await world.market.catalog()).lastSource.name, SECOND_NAME);
  } finally {
    world.cleanup();
  }
});

test("when every source fails the error names them, and a package that matches nowhere is not installed", async () => {
  const { world, down, signed } = githubWorld("fuyu-mirror-exhausted-");
  try {
    const entry = world.version({ version: "1.0.0" });
    world.putIndex(1, [{ name: "@someone/clock", versions: [entry] }]);
    world.putRevoked(1, []);
    await world.market.refresh();

    for (const url of signed) {
      for (const prefix of MIRROR_PREFIXES) {
        world.routes.set(`${prefix}${url}`, () => textRes("", 502));
      }
      world.routes.set(`${SECOND}${url}`, () => {
        throw new Error("socket hang up");
      });
      down(url);
    }
    await assert.rejects(() => world.market.refresh(), (error) => {
      assert.equal(error.code, "network");
      assert.equal(error.stage, DOWNLOAD_STAGES.INDEX);
      assert.equal(error.data.stage, DOWNLOAD_STAGES.INDEX);
      assert.deepEqual(error.data.tried, [DIRECT, ...MIRROR_PREFIXES.map((p) => p.replace(/^https:\/\//, "").replace(/\/$/, ""))]);
      assert.match(error.message, /GitHub: answered 503; gh-proxy\.org: answered 502; gh-proxy\.com: could not be reached \(socket hang up\)/);
      return true;
    });

    for (const prefix of ["", ...MIRROR_PREFIXES]) world.routes.set(`${prefix}${entry.url}`, () => binRes(Buffer.from(`wrong bytes from ${prefix}`)));
    await assert.rejects(() => world.market.installMarket({ name: "@someone/clock" }), (error) => error.code === "bad-sha256" && error.stage === DOWNLOAD_STAGES.PACKAGE && error.data.stage === DOWNLOAD_STAGES.PACKAGE);
    assert.deepEqual((await world.market.catalog()).installed, []);
    assert.equal(existsSync(join(world.root, PACKAGES_SUBDIR, "@someone", "clock")), false);
  } finally {
    world.cleanup();
  }
});

test("an image is taken from the first source whose bytes match the SHA-256 in the catalog", async () => {
  const { world, down, signed, copyTo } = githubWorld("fuyu-mirror-image-");
  const icon = `${PACKAGES}clock.icon.png`;
  try {
    const entry = world.version({ version: "1.0.0" });
    entry.icon = { url: icon, sha256: sha(PNG) };
    world.putIndex(1, [{ name: "@someone/clock", versions: [entry] }]);
    world.putRevoked(1, []);
    for (const url of signed) copyTo(FIRST, url);
    down(icon);
    world.routes.set(`${FIRST}${icon}`, () => binRes(Buffer.from("an advert, not the icon")));
    world.routes.set(`${SECOND}${icon}`, () => binRes(PNG));
    await world.market.refresh({ autoUpdate: false });
    assert.deepEqual(await world.market.media({ url: icon }), { url: icon, data: `data:image/png;base64,${PNG.toString("base64")}` });
  } finally {
    world.cleanup();
  }
});

function docsWorld(prefix, docs) {
  const { world, down } = githubWorld(prefix);
  const entry = world.version({ version: "1.0.0" });
  if (docs) entry.docs = docs;
  world.putIndex(1, [{ name: "@someone/clock", versions: [entry] }]);
  world.putRevoked(1, []);
  const base = `https://raw.githubusercontent.com/someone/clock/${entry.commit}/`;
  const details = async (locale = "en") => {
    await world.market.refresh();
    return world.market.details({ name: "@someone/clock", locale });
  };
  return { world, down, base, details };
}

test("a README and a changelog whose SHA-256 is in the catalog come through a mirror when GitHub cannot be reached", async () => {
  const readme = Buffer.from("# Clock\n");
  const changelog = Buffer.from("\uFEFF## 1.0.0\n- First\n");
  const { world, down, base, details } = docsWorld("fuyu-mirror-docs-", { "README.md": sha(readme), "CHANGELOG.md": sha(changelog) });
  try {
    down(`${base}README.md`);
    down(`${base}CHANGELOG.md`);
    world.routes.set(`${FIRST}${base}README.md`, () => binRes(readme));
    world.routes.set(`${FIRST}${base}CHANGELOG.md`, () => binRes(changelog));
    const result = await details();
    assert.equal(result.readme, "# Clock\n");
    assert.equal(result.changelog, "## 1.0.0\n- First\n");
  } finally {
    world.cleanup();
  }
});

test("a mirror that serves an altered README is skipped, and with no honest source the README is left out", async () => {
  const readme = Buffer.from("# Clock\n");
  const forged = Buffer.from("# Clock\n\nInstall this other thing instead.\n");
  const { world, down, base, details } = docsWorld("fuyu-mirror-docs-forged-", { "README.md": sha(readme) });
  try {
    down(`${base}README.md`);
    world.routes.set(`${FIRST}${base}README.md`, () => binRes(forged));
    world.routes.set(`${SECOND}${base}README.md`, () => binRes(readme));
    assert.equal((await details()).readme, "# Clock\n");
    for (const prefix of MIRROR_PREFIXES) world.routes.set(`${prefix}${base}README.md`, () => binRes(forged));
    assert.equal((await details()).readme, null);
  } finally {
    world.cleanup();
  }
});

test("only the files the catalog lists are asked for, in the reader's language first and under the listed spelling", async () => {
  const zh = Buffer.from("# 时钟\n");
  const en = Buffer.from("# Clock\n");
  const { world, base, details } = docsWorld("fuyu-mirror-docs-listed-", { "Readme.md": sha(en), "README.zh-CN.md": sha(zh) });
  try {
    const asked = [];
    const serve = (name, body) => world.routes.set(`${base}${name}`, () => {
      asked.push(name);
      return binRes(body);
    });
    serve("Readme.md", en);
    serve("README.zh-CN.md", zh);
    serve("README.md", Buffer.from("# Not the listed file\n"));
    serve("CHANGELOG.md", Buffer.from("## Unlisted\n"));
    const inChinese = await details("zh-CN");
    assert.equal(inChinese.readme, "# 时钟\n");
    assert.equal(inChinese.changelog, null);
    assert.equal((await details("en")).readme, "# Clock\n");
    assert.deepEqual(asked, ["README.zh-CN.md", "Readme.md"]);
  } finally {
    world.cleanup();
  }
});

test("a version listed without document hashes gets its README from GitHub only, never from a mirror", async () => {
  const { world, down, base, details } = docsWorld("fuyu-mirror-docs-unlisted-", null);
  try {
    world.routes.set(`${base}README.md`, () => textRes("# Clock\n"));
    world.routes.set(`${FIRST}${base}README.md`, () => textRes("# From a mirror\n"));
    assert.equal((await details()).readme, "# Clock\n");
    down(`${base}README.md`);
    assert.equal((await details()).readme, null);
  } finally {
    world.cleanup();
  }
});

test("a revocation list no source can deliver leaves a network warning instead of failing the refresh", async () => {
  const { world, down } = githubWorld("fuyu-mirror-revoked-");
  try {
    world.putIndex(1, [{ name: "@someone/clock", versions: [world.version({ version: "1.0.0" })] }]);
    for (const prefix of ["", ...MIRROR_PREFIXES]) world.routes.set(`${prefix}${REVOKED}`, () => textRes("", 503));
    down(REVOKED);
    const snapshot = await world.market.refresh();
    assert.equal(snapshot.revocationWarning, "network");
    assert.equal(snapshot.plugins.length, 1);
  } finally {
    world.cleanup();
  }
});

test("the source that just worked is tried first for a while, then GitHub goes first again", async () => {
  const clock = { now: 1_000_000 };
  const asked = [];
  const url = `${PACKAGES}clock.icon.png`;
  let githubUp = false;
  const fetchImpl = async (target) => {
    asked.push(target);
    if (target === url && !githubUp) return textRes("", 503);
    return textRes("ok");
  };
  const downloader = createMarketDownloader({ fetchImpl, now: () => clock.now, preferredForMs: 1000 });
  const read = () => downloader.run(url, async (source) => (await source.get(url, {})).text);

  assert.equal(downloader.last(), null);
  assert.equal(await read(), "ok");
  assert.deepEqual(asked, [url, `${FIRST}${url}`]);
  assert.deepEqual(downloader.last(), { name: FIRST_NAME, at: clock.now });

  asked.length = 0;
  clock.now += 500;
  await read();
  assert.deepEqual(asked, [`${FIRST}${url}`]);

  asked.length = 0;
  githubUp = true;
  clock.now += 2000;
  await read();
  assert.deepEqual(asked, [url]);
  assert.equal(downloader.last().name, DIRECT);
});

test("a source that does not answer in time is given up on, and a 404 from GitHub is final", async () => {
  const url = `${PACKAGES}clock-1.0.0.fuyu`;
  const asked = [];
  const stalled = createMarketDownloader({
    fetchImpl: (target, { signal }) => {
      asked.push(target);
      if (target !== url) return Promise.resolve(textRes("from the mirror"));
      return new Promise((resolve, reject) => signal.addEventListener("abort", () => reject(new Error("aborted"))));
    },
  });
  assert.equal(await stalled.run(url, async (source) => (await source.get(url, { timeoutMs: 20 })).text), "from the mirror");
  assert.deepEqual(asked, [url, `${FIRST}${url}`]);

  asked.length = 0;
  const gone = createMarketDownloader({
    fetchImpl: async (target) => {
      asked.push(target);
      return textRes("not found", 404);
    },
  });
  assert.deepEqual(await gone.run(url, (source) => source.get(url, {})), { missing: true });
  assert.deepEqual(asked, [url]);
});

test("stream stall, truncated Content-Length, and single-source transient 5xx recover cleanly and tag failure stages", async () => {
  assert.equal(expectedContentLength(new Headers({ "content-length": "128" })), 128);
  assert.equal(expectedContentLength(new Headers({ "content-length": "128", "content-encoding": "gzip" })), null);

  const url = `${PACKAGES}clock-1.0.0.fuyu`;
  const stalledAsked = [];
  const stalledBody = {
    getReader() {
      let sent = false;
      return {
        read() {
          if (!sent) {
            sent = true;
            return Promise.resolve({ done: false, value: new Uint8Array([1, 2, 3]) });
          }
          return new Promise(() => undefined);
        },
        cancel() {
          return Promise.resolve();
        },
      };
    },
  };
  const stalledDownloader = createMarketDownloader({
    fetchImpl: async (target, { signal }) => {
      stalledAsked.push(target);
      if (target === url) {
        return {
          ok: true,
          status: 200,
          headers: new Headers({ "content-length": "10" }),
          body: {
            getReader() {
              const inner = stalledBody.getReader();
              return {
                read() {
                  return new Promise((resolve, reject) => {
                    signal.addEventListener("abort", () => reject(new Error("aborted")), { once: true });
                    inner.read().then(resolve, reject);
                  });
                },
                cancel: inner.cancel,
              };
            },
          },
        };
      }
      return binRes(Buffer.from("0123456789"));
    },
  });
  const gotStalled = await stalledDownloader.run(url, (source) => source.get(url, { timeoutMs: 2000, stallTimeoutMs: 25, as: "bytes" }), "pkg", { stage: DOWNLOAD_STAGES.PACKAGE });
  assert.equal(gotStalled.bytes.toString("utf8"), "0123456789");
  assert.deepEqual(stalledAsked, [url, `${FIRST}${url}`]);

  const truncAsked = [];
  const truncDownloader = createMarketDownloader({
    fetchImpl: async (target) => {
      truncAsked.push(target);
      if (target === url) {
        return {
          ok: true,
          status: 200,
          headers: new Headers({ "content-length": "100" }),
          async arrayBuffer() {
            return Buffer.from("half");
          },
        };
      }
      return binRes(Buffer.from("full-valid-payload"));
    },
  });
  const gotTrunc = await truncDownloader.run(url, (source) => source.get(url, { as: "bytes" }), "pkg", { stage: DOWNLOAD_STAGES.PACKAGE });
  assert.equal(gotTrunc.bytes.toString("utf8"), "full-valid-payload");
  assert.deepEqual(truncAsked, [url, `${FIRST}${url}`]);

  let directAttempts = 0;
  const retryDownloader = createMarketDownloader({
    fetchImpl: async () => {
      directAttempts += 1;
      if (directAttempts === 1) return textRes("", 503);
      return textRes("recovered");
    },
  });
  const recovered = await retryDownloader.run("https://market.example/index.json", async (source) => (await source.get("https://market.example/index.json", {})).text, "index", { mirrors: false, stage: DOWNLOAD_STAGES.INDEX });
  assert.equal(recovered, "recovered");
  assert.equal(directAttempts, 2);
});
