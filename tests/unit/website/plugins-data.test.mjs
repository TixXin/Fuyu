import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { mkdtemp, readFile, rm, writeFile, mkdir } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { buildPluginsData, compareVersions, fundingUrl, isUsableIndex, pickVersion } from "../../../src/website/scripts/market-data.mjs";
import { localizeIcons } from "../../../src/website/scripts/plugin-icons.mjs";

const ICON = Buffer.from("<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
const iconSha = createHash("sha256").update(ICON).digest("hex");

function version(v, extra = {}) {
  return {
    version: v,
    repository: "https://github.com/Someone/repo",
    platforms: ["windows", "macos"],
    publishedAt: "2026-12-01T00:00:00Z",
    icon: { url: `https://example.com/icon-${v}.svg`, sha256: iconSha },
    manifest: {
      displayName: { "zh-CN": "时钟", en: "Clock" },
      description: { "zh-CN": "一个时钟", en: "A clock" },
      network: [],
      categories: ["utilities"],
      ...extra,
    },
  };
}

const INDEX = {
  format: 3,
  serial: 7,
  generatedAt: "2026-12-11T00:00:00Z",
  plugins: [
    { name: "@someone/clock", publisher: { github: "Someone", official: false }, stats: { installs: 5 }, versions: [version("1.0.0"), version("1.2.0", { funding: "https://example.com/sponsor", network: ["api.example.com"] }), version("2.0.0-beta.1")] },
    { name: "@fuyu/weather", publisher: { github: "TixXin", official: true }, stats: { installs: 90 }, versions: [version("1.0.0", { categories: ["information"] })] },
    { name: "@other/quiet", publisher: { github: "Other", official: false }, curation: { tier: "recommended" }, versions: [version("0.1.0", { funding: "http://insecure.example/pay" })] },
  ],
};

test("version choice skips prereleases and compares numerically", () => {
  assert.equal(compareVersions("1.10.0", "1.9.0") > 0, true);
  assert.equal(compareVersions("1.0.0-rc.1", "1.0.0") < 0, true);
  assert.equal(pickVersion(INDEX.plugins[0].versions).version, "1.2.0");
});

test("funding accepts https strings, lists and objects only", () => {
  assert.equal(fundingUrl({ funding: "https://example.com/a" }), "https://example.com/a");
  assert.equal(fundingUrl({ funding: { url: "https://example.com/b" } }), "https://example.com/b");
  assert.equal(fundingUrl({ funding: [{ type: "x" }, "https://example.com/c"] }), "https://example.com/c");
  assert.equal(fundingUrl({ funding: "http://example.com/d" }), null);
  assert.equal(fundingUrl({ funding: "javascript:alert(1)" }), null);
  assert.equal(fundingUrl({}), null);
});

test("index turns into the website plugin list sorted by downloads", () => {
  const data = buildPluginsData(INDEX, "test");
  assert.deepEqual(data.plugins.map((p) => p.name), ["@fuyu/weather", "@someone/clock", "@other/quiet"]);
  const clock = data.plugins[1];
  assert.equal(clock.version, "1.2.0");
  assert.equal(clock.network, true);
  assert.equal(clock.funding, "https://example.com/sponsor");
  assert.equal(clock.author, "Someone");
  assert.equal(clock.authorUrl, "https://github.com/Someone");
  assert.equal(clock.installLink, "fuyu://market/install/@someone/clock");
  assert.equal(clock.category, "tools");
  assert.equal(data.plugins[0].category, "info");
  assert.equal(data.plugins[0].official, true);
  assert.equal(data.plugins[2].tier, "recommended");
  assert.equal(data.plugins[2].funding, null);
  assert.equal(data.plugins[2].installs, 0);
  assert.equal(data.plugins.every((p) => p.likes === null), true);
});

test("an empty or foreign index is refused", () => {
  assert.equal(isUsableIndex({ format: 3, plugins: [] }), false);
  assert.equal(isUsableIndex({ format: 2, plugins: [{}] }), false);
  assert.throws(() => buildPluginsData({ format: 3, plugins: [] }));
});

test("icons are saved locally, checked against the index hash, and stale files go", async () => {
  const dir = await mkdtemp(join(tmpdir(), "fuyu-website-icons-"));
  try {
    await mkdir(join(dir, "plugin-icons"), { recursive: true });
    await writeFile(join(dir, "plugin-icons", "gone-old.svg"), "x");
    await writeFile(join(dir, "plugin-icons", "other-quiet.svg"), "kept");
    const plugins = buildPluginsData(INDEX, "test").plugins;
    const calls = [];
    const fetchImpl = async (url) => {
      calls.push(url);
      if (url.includes("icon-0.1.0")) return { ok: true, arrayBuffer: async () => Buffer.from("tampered") };
      return { ok: true, arrayBuffer: async () => ICON };
    };
    const out = await localizeIcons(plugins, { publicDir: dir, fetchImpl });
    assert.equal(out.find((p) => p.id === "someone/clock").icon, "plugin-icons/someone-clock.svg");
    assert.equal(out.find((p) => p.id === "other/quiet").icon, "plugin-icons/other-quiet.svg");
    assert.equal(await readFile(join(dir, "plugin-icons", "other-quiet.svg"), "utf8"), "kept");
    assert.equal(existsSync(join(dir, "plugin-icons", "gone-old.svg")), false);
    assert.equal(out.every((p) => !("iconSource" in p)), true);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

test("the committed snapshot is a usable fallback", async () => {
  const text = await readFile(new URL("../../../src/website/src/data/plugins.generated.json", import.meta.url), "utf8");
  const data = JSON.parse(text);
  assert.equal(data.plugins.length > 0, true);
  const ids = new Set();
  for (const p of data.plugins) {
    assert.equal(ids.has(p.id), false);
    ids.add(p.id);
    assert.match(p.installLink, /^fuyu:\/\/market\/install\/@[a-z0-9-]+\/[a-z0-9._-]+$/);
    assert.match(p.authorUrl, /^https:\/\/github\.com\//);
    assert.equal(p.funding === null || p.funding.startsWith("https://"), true);
    assert.equal(Number.isInteger(p.installs) && p.installs >= 0, true);
    if (p.icon) assert.equal(existsSync(new URL(`../../../src/website/public/${p.icon}`, import.meta.url)), true);
  }
});
