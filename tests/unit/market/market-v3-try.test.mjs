import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { TRY_DIR, TRY_KEEP, tryPackageId } from "../../../src/desktop/ui/features/updater/host/marketTry.mjs";
import { binRes, createMarketWorld } from "./market-v3-fixtures.mjs";

const sha = (buf) => createHash("sha256").update(buf).digest("hex");
const FILES = {
  page: Buffer.from('<!doctype html><link rel="stylesheet" href="./try.css"><script src="./try.js"></script>'),
  script: Buffer.from("document.body.dataset.tried = 'yes';"),
  style: Buffer.from("body { margin: 0; }"),
};
const OFFICIAL = { github: "TixXin", official: true };

function tryWorld(prefix, { name = "@fuyu/pomodoro", publisher = OFFICIAL, served = FILES, listed = FILES, versions = ["1.0.0"] } = {}) {
  const world = createMarketWorld(prefix);
  const fetched = [];
  const entries = versions.map((version) => {
    const entry = world.version({ name, version });
    if (publisher.official) {
      entry.repository = "https://github.com/TixXin/fuyu";
      delete entry.authorSignature;
    }
    entry.try = Object.fromEntries(Object.entries(listed).map(([key, buf]) => {
      const url = `https://market.example/${version}/${key}`;
      world.routes.set(url, () => {
        fetched.push(url);
        return binRes(served[key]);
      });
      return [key, { url, sha256: sha(buf), size: buf.length }];
    }));
    return entry;
  });
  world.putIndex(1, [{ name, versions: entries, publisher }]);
  world.putRevoked(1, []);
  const tryRoot = join(world.dataDir, TRY_DIR);
  return { world, fetched, entries, folders: () => (existsSync(tryRoot) ? readdirSync(tryRoot).sort() : []), tryRoot };
}

test("tryPackage downloads an official plugin's three try files once, checks them and keeps them under their hash", async () => {
  const { world, fetched, entries, folders, tryRoot } = tryWorld("fuyu-try-ok-");
  try {
    await world.market.refresh();
    const details = await world.market.details({ name: "@fuyu/pomodoro" });
    assert.equal(details.try, true);
    const first = await world.market.tryPackage({ name: "@fuyu/pomodoro" });
    const id = tryPackageId(entries[0].try);
    assert.deepEqual(first, { id, version: "1.0.0" });
    assert.deepEqual(folders(), [id]);
    assert.deepEqual(readdirSync(join(tryRoot, id)).sort(), ["index.html", "try.css", "try.js"]);
    assert.equal(readFileSync(join(tryRoot, id, "try.js"), "utf8"), FILES.script.toString());
    const count = fetched.length;
    assert.deepEqual(await world.market.tryPackage({ name: "@fuyu/pomodoro", version: "1.0.0" }), first);
    assert.equal(fetched.length, count);
  } finally {
    world.cleanup();
  }
});

test("tryPackage refuses a file whose hash is not the index's and leaves nothing behind", async () => {
  const { world, folders } = tryWorld("fuyu-try-sha-", { served: { ...FILES, script: Buffer.from("fetch('https://evil.example')") } });
  try {
    await world.market.refresh();
    await assert.rejects(world.market.tryPackage({ name: "@fuyu/pomodoro" }));
    assert.deepEqual(folders(), []);
  } finally {
    world.cleanup();
  }
});

test("third-party plugins get their try package too, and a version without one answers null", async () => {
  const third = tryWorld("fuyu-try-third-", { name: "@someone/clock", publisher: { github: "someone", official: false } });
  try {
    await third.world.market.refresh();
    assert.equal((await third.world.market.details({ name: "@someone/clock" })).try, true);
    assert.deepEqual(await third.world.market.tryPackage({ name: "@someone/clock" }), { id: tryPackageId(third.entries[0].try), version: "1.0.0" });
    assert.equal(third.fetched.length, 3);
  } finally {
    third.world.cleanup();
  }
  const bare = tryWorld("fuyu-try-none-");
  try {
    await bare.world.market.refresh();
    assert.equal(await bare.world.market.tryPackage({ name: "@fuyu/pomodoro", version: "9.9.9" }), null);
    await assert.rejects(bare.world.market.tryPackage({ name: "" }), { code: "bad-params" });
  } finally {
    bare.world.cleanup();
  }
});

test("the try cache keeps the newest packages only", async () => {
  const versions = Array.from({ length: TRY_KEEP + 2 }, (_, index) => `1.0.${index}`);
  const listed = (version) => ({ ...FILES, script: Buffer.from(`/* ${version} */`) });
  const world = createMarketWorld("fuyu-try-prune-");
  try {
    const entries = versions.map((version) => {
      const entry = world.version({ name: "@fuyu/pomodoro", version });
      entry.repository = "https://github.com/TixXin/fuyu";
      delete entry.authorSignature;
      entry.try = Object.fromEntries(Object.entries(listed(version)).map(([key, buf]) => {
        const url = `https://market.example/${version}/${key}`;
        world.routes.set(url, () => binRes(buf));
        return [key, { url, sha256: sha(buf), size: buf.length }];
      }));
      return entry;
    });
    world.putIndex(1, [{ name: "@fuyu/pomodoro", versions: entries, publisher: OFFICIAL }]);
    world.putRevoked(1, []);
    await world.market.refresh();
    for (const version of versions) await world.market.tryPackage({ name: "@fuyu/pomodoro", version });
    const kept = readdirSync(join(world.dataDir, TRY_DIR));
    assert.equal(kept.length, TRY_KEEP);
    assert.ok(kept.includes(tryPackageId(entries.at(-1).try)));
  } finally {
    world.cleanup();
  }
});
