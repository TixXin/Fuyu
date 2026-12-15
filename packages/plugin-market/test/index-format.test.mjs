import assert from "node:assert/strict";
import { test } from "node:test";
import { MAX_TRY_BYTES, TRY_FILES, parseName, validateIndex } from "../src/index.mjs";
import { index, makeKey, plugin, version } from "./fixtures.mjs";

const author = makeKey();
const paths = (doc, options) => validateIndex(doc, options).map((p) => p.path);

test("a well-formed index has no problems", () => {
  assert.deepEqual(validateIndex(index([plugin({ author })])), []);
});

test("plugin names must be scoped and lowercase", () => {
  assert.deepEqual(parseName("@someone/fuyu-weather"), { scope: "someone", name: "fuyu-weather" });
  for (const bad of ["weather", "@Someone/weather", "@someone/", "@/x", "io.github.someone.weather", null]) assert.equal(parseName(bad), null, String(bad));
});

test("header fields are checked", () => {
  const doc = { ...index([]), format: 2, serial: -1, generatedAt: "yesterday", expires: "2026-11-15" };
  assert.deepEqual(paths(doc), ["format", "serial", "generatedAt", "expires"]);
  const backwards = { ...index([]), expires: "2000-01-01T00:00:00Z" };
  assert.deepEqual(paths(backwards), ["expires"]);
  assert.deepEqual(paths(null), [""]);
});

test("each version field is checked", () => {
  const entry = {
    ...version("@someone/weather", author),
    version: "1.0",
    commit: "abc",
    engines: { fuyu: "" },
    platforms: ["linux"],
    url: "http://example.com/x.fuyu",
    sha256: "A".repeat(64),
    size: 0,
    publishedAt: "now",
    reviewedAt: undefined,
    urgent: { reason: { en: "fix" } },
    icon: { url: "https://example.com/i.png" },
    screenshots: new Array(7).fill({ url: "https://example.com/s.png", sha256: "c".repeat(64) }),
  };
  const p = plugin({ author, versions: [entry] });
  assert.deepEqual(paths(index([p])), [
    "plugins[0].versions[0].version",
    "plugins[0].versions[0].commit",
    "plugins[0].versions[0].engines.fuyu",
    "plugins[0].versions[0].platforms",
    "plugins[0].versions[0].url",
    "plugins[0].versions[0].sha256",
    "plugins[0].versions[0].size",
    "plugins[0].versions[0].publishedAt",
    "plugins[0].versions[0].reviewedAt",
    "plugins[0].versions[0].urgent.reason",
    "plugins[0].versions[0].icon.sha256",
    "plugins[0].versions[0].screenshots",
  ]);
});

test("the manifest summary is checked", () => {
  const entry = version("@someone/weather", author);
  entry.manifest = { ...entry.manifest, displayName: { en: "x" }, nodeApis: "fs", inject: { required: [] }, commands: [{}], requires: { "@a/b": "nope" }, enhances: { "@a/c": "nope" } };
  assert.deepEqual(paths(index([plugin({ author, versions: [entry] })])), [
    "plugins[0].versions[0].manifest.displayName",
    "plugins[0].versions[0].manifest.nodeApis",
    "plugins[0].versions[0].manifest.inject.optional",
    "plugins[0].versions[0].manifest.commands[0]",
    "plugins[0].versions[0].manifest.requires",
    "plugins[0].versions[0].manifest.enhances",
  ]);
  const good = version("@someone/weather", author);
  good.manifest = { ...good.manifest, enhances: { "@fuyu/base-desktop-widgets": "^1.0.0" } };
  assert.deepEqual(paths(index([plugin({ author, versions: [good] })])), []);
});

test("the declared abilities in the manifest summary are optional, and must be a list of strings when present", () => {
  const listed = version("@someone/weather", author);
  listed.manifest = { ...listed.manifest, permissions: ["system:read", "system:audio"] };
  const bare = version("@someone/clock", author);
  delete bare.manifest.permissions;
  assert.deepEqual(paths(index([plugin({ author, versions: [listed] }), plugin({ author, name: "@someone/clock", versions: [bare] })])), []);
  const broken = version("@someone/weather", author);
  broken.manifest = { ...broken.manifest, permissions: "system:read" };
  assert.deepEqual(paths(index([plugin({ author, versions: [broken] })])), ["plugins[0].versions[0].manifest.permissions"]);
});

test("search keywords and document hashes are optional, and checked when present", () => {
  const listed = version("@someone/weather", author);
  listed.manifest = { ...listed.manifest, keywords: ["天气预报", "forecast"] };
  listed.docs = { "README.md": "d".repeat(64), "README.zh-CN.md": "e".repeat(64), "CHANGELOG.md": "f".repeat(64) };
  assert.deepEqual(paths(index([plugin({ author, versions: [listed] })])), []);

  const bad = version("@someone/weather", author);
  bad.manifest = { ...bad.manifest, keywords: ["ok", ""] };
  bad.docs = { "README.md": "D".repeat(64), "readme.md": "d".repeat(64), "../README.md": "d".repeat(64), "dist/host.js": "d".repeat(64), "LICENSE": "d".repeat(64) };
  assert.deepEqual(paths(index([plugin({ author, versions: [bad] })])), [
    "plugins[0].versions[0].manifest.keywords",
    "plugins[0].versions[0].docs.README.md",
    "plugins[0].versions[0].docs.readme.md",
    "plugins[0].versions[0].docs.../README.md",
    "plugins[0].versions[0].docs.dist/host.js",
    "plugins[0].versions[0].docs.LICENSE",
  ]);

  const crowded = version("@someone/weather", author);
  crowded.manifest = { ...crowded.manifest, keywords: Array.from({ length: 33 }, (_, i) => `k${i}`) };
  crowded.docs = Object.fromEntries(Array.from({ length: 17 }, (_, i) => [`README.l${String.fromCharCode(97 + i)}.md`, "d".repeat(64)]));
  assert.deepEqual(paths(index([plugin({ author, versions: [crowded] })])), ["plugins[0].versions[0].manifest.keywords", "plugins[0].versions[0].docs"]);
  assert.deepEqual(paths(index([plugin({ author, versions: [{ ...version("@someone/weather", author), docs: [] }] })])), ["plugins[0].versions[0].docs"]);
});

test("a third-party repository must belong to the name's scope", () => {
  const p = plugin({ author, versions: [version("@someone/weather", author, { repository: "https://github.com/impostor/weather" })] });
  assert.deepEqual(paths(index([p])), ["plugins[0].versions[0].repository"]);
  const cased = plugin({ author, versions: [version("@someone/weather", author, { repository: "https://github.com/SomeOne/weather" })] });
  assert.deepEqual(paths(index([cased])), []);
});

test("third-party versions need an author signature from a listed key", () => {
  const unsigned = plugin({ author, versions: [version("@someone/weather", author, { sign: false })] });
  assert.deepEqual(paths(index([unsigned])), ["plugins[0].versions[0].authorSignature"]);
  const stranger = makeKey();
  const foreign = plugin({ author, versions: [version("@someone/weather", stranger)] });
  assert.deepEqual(paths(index([foreign])), ["plugins[0].versions[0].authorSignature.keyId"]);
  assert.deepEqual(paths(index([{ ...plugin({ author }), authorKeys: [] }])), ["plugins[0].authorKeys", "plugins[0].versions[0].authorSignature.keyId"]);
  const badKey = { keyId: "0000000000000000", publicKey: author.entry.publicKey };
  assert.deepEqual(paths(index([{ ...plugin({ author }), authorKeys: [badKey, author.entry] }])), ["plugins[0].authorKeys"]);
});

test("only the official scope is official, and it comes from the official repository", () => {
  const official = (repository, extra = {}) => ({
    name: "@fuyu/countdown",
    publisher: { github: "TixXin", official: true },
    authorKeys: [],
    versions: [{ ...version("@fuyu/countdown", null, { repository, sign: false }), ...extra }],
  });
  assert.deepEqual(paths(index([official("https://github.com/TixXin/fuyu")])), []);
  assert.deepEqual(paths(index([official("https://github.com/someone/fuyu")])), ["plugins[0].versions[0].repository"]);
  assert.deepEqual(paths(index([official("https://github.com/TixXin/fuyu", { authorSignature: { keyId: "a", signature: "b" } })])), ["plugins[0].versions[0].authorSignature"]);
  const claimed = { ...plugin({ author }), publisher: { github: "someone", official: true } };
  assert.ok(paths(index([claimed])).includes("plugins[0].publisher.official"));
  const renamed = official("https://github.com/acme/island", {});
  assert.deepEqual(paths(index([renamed]), { officialRepository: "https://github.com/acme/island" }), []);
});

test("duplicate names and versions are reported", () => {
  const p = plugin({ author, versions: [version("@someone/weather", author), version("@someone/weather", author)] });
  assert.deepEqual(paths(index([p, plugin({ author })])), ["plugins[0].versions[1]", "plugins[1]"]);
});

test("unknown fields are ignored for forward compatibility", () => {
  const p = { ...plugin({ author }), likes: 3 };
  assert.deepEqual(validateIndex({ ...index([p]), mirrors: [] }), []);
});

test("a version's try package is optional: three https files with SHA-256 and a size up to MAX_TRY_BYTES", () => {
  const file = (name, size = 1200) => ({ url: `https://example.com/${name}`, sha256: "a".repeat(64), size });
  const listed = version("@someone/weather", author);
  listed.try = { page: file("p.html"), script: file("t.js", 300_000), style: file("t.css") };
  assert.deepEqual(paths(index([plugin({ author, versions: [listed] })])), []);

  const bad = version("@someone/weather", author);
  bad.try = { page: { ...file("p.html"), url: "http://example.com/p.html" }, script: file("t.js", MAX_TRY_BYTES + 1), style: { url: "https://example.com/t.css", sha256: "a".repeat(64) } };
  assert.deepEqual(paths(index([plugin({ author, versions: [bad] })])), [
    "plugins[0].versions[0].try.page.url",
    "plugins[0].versions[0].try.script.size",
    "plugins[0].versions[0].try.style.size",
  ]);
  assert.deepEqual(paths(index([plugin({ author, versions: [{ ...version("@someone/weather", author), try: { page: file("p.html") } }] })])), ["plugins[0].versions[0].try.script", "plugins[0].versions[0].try.style"]);
  assert.deepEqual(TRY_FILES, ["page", "script", "style"]);
});

test("plugin curation tiers and read-only stats are validated and official tier cannot be spoofed", () => {
  const valid = {
    ...plugin({ author }),
    curation: {
      tier: "recommended",
      reviewedBy: "TixXin",
      reviewedAt: "2026-12-08T12:00:00Z",
      note: { "zh-CN": "体验流畅，权限克制", en: "Polished and minimal permissions" },
    },
    stats: { installs: 1280 },
  };
  assert.deepEqual(paths(index([valid])), []);

  const spoofed = {
    ...plugin({ author }),
    curation: {
      tier: "official",
      reviewedBy: "",
      reviewedAt: "not-a-date",
      note: { "zh-CN": "缺英文" },
    },
    stats: { installs: -5 },
  };
  assert.deepEqual(paths(index([spoofed])), [
    "plugins[0].curation.tier",
    "plugins[0].curation.reviewedBy",
    "plugins[0].curation.reviewedAt",
    "plugins[0].curation.note",
    "plugins[0].stats.installs",
  ]);
});
