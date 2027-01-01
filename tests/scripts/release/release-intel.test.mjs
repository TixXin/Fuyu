import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import test from "node:test";
import { darwinProblems } from "../../../scripts/release/after-release.mjs";
import { finishBuilds, startBuilds } from "../../../scripts/release/builds.mjs";
import { addIntel, withChecksum, withIntelEntries } from "../../../scripts/release/intel.mjs";
import { findIntelRun, macFiles } from "../../../scripts/release/mac-build.mjs";
import { downloadLinks, intelNotes } from "../../../scripts/release/notes-draft.mjs";
import { addToSite } from "../../../scripts/release/site-import.mjs";
import { minisignSignature } from "./fakeSignature.mjs";

const VERSION = "1.2.3-beta.4";
const REVISION = "a".repeat(40);
const TITLE = `Release macOS build ${VERSION} at ${REVISION} (Intel)`;
const SIGNATURE = minisignSignature(`timestamp:1\tfile:Fuyu_${VERSION}_x64.app.tar.gz\tversion:${VERSION}`);
const reply = (stdout = "", status = 0) => ({ status, stdout, stderr: "" });
const digest = (body) => createHash("sha256").update(body).digest("hex");

test("the notes get Intel links next to the Apple silicon ones, once", () => {
  const links = downloadLinks(VERSION);
  const text = `${links.zh}\n\n${links.en}\n\n- \`Fuyu_${VERSION}_aarch64.dmg\`: macOS installer for Apple silicon.\n`;
  const once = intelNotes(text, VERSION);
  assert.equal(once.split(`/Fuyu_${VERSION}_x64.dmg)`).length - 1, 3);
  assert.match(once, /- `Fuyu_1\.2\.3-beta\.4_x64\.dmg`: experimental/);
  assert.ok(once.includes(`_aarch64.dmg) · [Mac（Intel，实验版）]`));
  assert.equal(intelNotes(once, VERSION), once);
});

test("the manifest and the checksums only gain the Intel entries", () => {
  const manifest = { version: VERSION, notes: "old", pub_date: "x", platforms: { "darwin-aarch64": { signature: "arm", url: "arm" } } };
  const next = withIntelEntries(manifest, { version: VERSION, signature: `${SIGNATURE}\n`, url: "https://x/intel", notes: "new" });
  assert.deepEqual(next.platforms["darwin-aarch64"], manifest.platforms["darwin-aarch64"]);
  assert.deepEqual(next.platforms["darwin-x86_64"], { signature: SIGNATURE, url: "https://x/intel" });
  assert.equal(next.pub_date, "x");
  assert.throws(() => withIntelEntries(manifest, { version: "1.2.4", signature: SIGNATURE, url: "u", notes: "" }), /is for 1\.2\.3-beta\.4/);
  assert.throws(() => withIntelEntries({ ...manifest, version: "1.2.4" }, { version: "1.2.4", signature: SIGNATURE, url: "u", notes: "" }), /signed for version/);
  assert.equal(withChecksum(withChecksum("aa  a.exe\n", "i.dmg", "11"), "i.dmg", "22"), "aa  a.exe\n22  i.dmg\n");
});

test("a run that built or is building this commit for Intel is reused, a failed or old one is not", () => {
  const now = Date.parse("2026-12-31T12:00:00Z");
  const base = { databaseId: 5, createdAt: "2026-12-31T11:00:00Z", event: "workflow_dispatch", displayTitle: TITLE, status: "completed", conclusion: "success" };
  const find = (runs) => findIntelRun(() => reply(JSON.stringify(runs)), { repo: "o/r", revision: REVISION, version: VERSION, now })?.databaseId ?? null;
  assert.equal(find([base]), 5);
  assert.equal(find([{ ...base, status: "in_progress", conclusion: "" }]), 5);
  assert.equal(find([{ ...base, conclusion: "cancelled" }]), null);
  assert.equal(find([{ ...base, createdAt: "2026-12-20T11:00:00Z" }]), null);
  assert.equal(find([{ ...base, displayTitle: TITLE.replace(" (Intel)", "") }]), null);
});

test("a release built on this Mac still gets its Intel version from GitHub, and does not wait for it", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-intel-flow-"));
  try {
    const started = [];
    let ready = null;
    const gh = {
      readyPrefetch: async () => {},
      startIntelBuild: (_run, input) => (started.push(input), { since: 1 }),
      findIntelRun: () => ready,
      finishIntelBuild: (_run, { runId }) => (assert.equal(runId, 9), null),
    };
    const context = {
      run: () => reply(`${REVISION}\n`),
      fail: (message) => assert.fail(message),
      version: VERSION,
      repo: "o/r",
      gh,
      options: { withMac: true, macHere: true, local: true, windowsRemote: false, usePrebuild: false, withIntel: true, platform: "darwin" },
      macLocal: { problem: () => null, build: () => null },
      paths: { prebuild: join(root, "prebuild.json"), prefetch: join(root, "prebuilt") },
    };
    const dirs = { releaseDir: join(root, "release"), macDir: join(root, "macos"), intelDir: join(root, "macos-x64") };
    const finish = () => finishBuilds(startBuilds(context), { ...context, dirs, buildLocally: async () => {} });
    assert.deepEqual(await finish(), { intel: false, intelLater: true });
    assert.deepEqual(started, [{ repo: "o/r", revision: REVISION, version: VERSION }]);
    ready = { databaseId: 9, conclusion: "success" };
    assert.deepEqual(await finish(), { intel: true, intelLater: false });
    context.options.withIntel = false;
    assert.deepEqual(await finish(), { intel: false, intelLater: false });
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

function published(root) {
  const links = downloadLinks(VERSION);
  const store = {
    assets: new Map([
      ["latest.json", JSON.stringify({ version: VERSION, notes: "", platforms: { "windows-x86_64": { signature: "w", url: "w" } } })],
      ["SHA256SUMS.txt", "aa  a.exe\n"],
    ]),
    channel: JSON.stringify({ version: VERSION, platforms: {} }),
    body: `${links.zh}\n${links.en}`,
    order: [],
  };
  const run = (_command, args) => {
    const [area, action, tag] = args;
    if (area === "api") return reply(`${REVISION}\n`);
    assert.equal(area, "release");
    if (action === "view") return reply(JSON.stringify({ isDraft: false, body: store.body, assets: [...store.assets].map(([name, body]) => ({ name, digest: `sha256:${digest(body)}` })) }));
    if (action === "edit") {
      store.body = readFileSync(args[args.indexOf("--notes-file") + 1], "utf8");
      return reply();
    }
    if (action === "download") {
      const dir = args[args.indexOf("--dir") + 1];
      for (const [at, arg] of args.entries()) if (arg === "--pattern") writeFileSync(join(dir, args[at + 1]), tag === "beta-channel" ? store.channel : store.assets.get(args[at + 1]));
      return reply();
    }
    const files = args.slice(3).filter((arg) => arg.startsWith(root));
    store.order.push(`${tag}: ${files.map((path) => basename(path)).join(" ")}`);
    for (const path of files) {
      const body = readFileSync(path, "utf8");
      if (tag === "beta-channel") store.channel = body;
      else store.assets.set(basename(path), body);
    }
    return reply();
  };
  return { store, run };
}

test("adding the Intel version uploads the files before the manifests, and running it again changes nothing", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-intel-add-"));
  try {
    const { store, run } = published(root);
    const build = {
      startIntelBuild: (_run, { revision }) => (assert.equal(revision, REVISION), { runId: 9 }),
      finishIntelBuild: (_run, { dir }) => {
        mkdirSync(dir, { recursive: true });
        const files = macFiles(dir, VERSION, "x64");
        writeFileSync(files.dmg, "dmg");
        writeFileSync(files.archive, "app");
        writeFileSync(files.signature, SIGNATURE);
        return null;
      },
    };
    const site = [];
    const options = { version: VERSION, repo: "o/r", wait: () => {}, build, toSite: async ({ tag }) => (site.push(tag), []), log: () => {} };
    assert.deepEqual(await addIntel(run, { ...options, dir: join(root, "a") }), []);
    assert.deepEqual(store.order, [
      `v${VERSION}: Fuyu_${VERSION}_x64.dmg Fuyu_${VERSION}_x64.app.tar.gz Fuyu_${VERSION}_x64.app.tar.gz.sig`,
      `v${VERSION}: latest.json SHA256SUMS.txt`,
      "beta-channel: latest.json",
    ]);
    assert.equal(store.channel, store.assets.get("latest.json"));
    assert.equal(store.assets.get("SHA256SUMS.txt"), `aa  a.exe\n${digest("dmg")}  Fuyu_${VERSION}_x64.dmg\n`);
    const first = new Map(store.assets);
    const failing = { startIntelBuild: () => assert.fail("nothing is built again"), finishIntelBuild: () => assert.fail() };
    await addIntel(run, { ...options, build: failing, dir: join(root, "b") });
    assert.deepEqual(store.assets, first);
    assert.deepEqual(site, [`v${VERSION}`, `v${VERSION}`]);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("a failed Intel build leaves the release as it was", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-intel-fail-"));
  try {
    const { store, run } = published(root);
    const build = { startIntelBuild: () => ({ since: 1 }), finishIntelBuild: () => "the Intel macOS build failed" };
    await assert.rejects(addIntel(run, { version: VERSION, repo: "o/r", dir: root, build, log: () => {} }), /build failed/);
    assert.deepEqual(store.order, []);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("the channels and the site are checked for the Intel entry", async () => {
  const entry = (arch) => ({ signature: "s", url: `https://x/Fuyu_${VERSION}_${arch}.app.tar.gz` });
  const arm = { "darwin-aarch64": entry("aarch64"), "darwin-aarch64-app": entry("aarch64") };
  const both = { ...arm, "darwin-x86_64": entry("x64"), "darwin-x86_64-app": entry("x64") };
  const channels = (platforms) => ({ stable: null, beta: { version: VERSION, platforms } });
  assert.deepEqual(darwinProblems(VERSION, channels(arm)), []);
  assert.equal(darwinProblems(VERSION, channels(arm), { intel: true }).length, 2);
  assert.deepEqual(darwinProblems(VERSION, channels(both), { intel: true }), []);

  const root = mkdtempSync(join(tmpdir(), "fuyu-intel-site-"));
  const kept = process.env.FUYU_SITE_DIR;
  process.env.FUYU_SITE_DIR = root;
  try {
    mkdirSync(join(root, "scripts"));
    writeFileSync(join(root, "scripts", "import-release.mjs"), "");
    const calls = [];
    const add = (platforms) => addToSite({ main: root, tag: `v${VERSION}`, version: VERSION, importer: async (...args) => (calls.push(args), true), fetchImpl: async () => ({ json: async () => ({ version: VERSION, platforms }) }) });
    assert.deepEqual(await add(both), []);
    assert.equal((await add(arm)).length, 1);
    assert.deepEqual(calls[0], [root, `v${VERSION}`, true]);
  } finally {
    if (kept === undefined) delete process.env.FUYU_SITE_DIR;
    else process.env.FUYU_SITE_DIR = kept;
    rmSync(root, { recursive: true, force: true });
  }
});
