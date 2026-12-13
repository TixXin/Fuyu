import assert from "node:assert/strict";
import { test } from "node:test";
import {
  MAX_MASCOTS,
  MAX_SOUND_PACKS,
  MAX_THEMES,
  hasDeclarativeAssets,
  isAssetOnlyManifest,
  mascotsOf,
  soundPacksOf,
  themesOf,
  validateManifest,
} from "../src/index.mjs";
import { samplePackage } from "./fixtures.mjs";

function assetOnlyPackage(assets = {}) {
  const pkg = samplePackage();
  pkg.fuyu = {
    manifest: 1,
    displayName: { "zh-CN": "霓虹套件", en: "Neon Pack" },
    description: { "zh-CN": "纯静态主题与音效", en: "Static theme and sound pack" },
    icon: "assets/icon.png",
    categories: ["utilities"],
    ...assets,
  };
  return pkg;
}

test("a zero-code asset-only plugin without host or client passes manifest validation", () => {
  const pkg = assetOnlyPackage({
    themes: [
      { id: "cyber", name: { "zh-CN": "赛博", en: "Cyber" }, description: "Neon dark", file: "themes/cyber.json" },
    ],
    mascots: [
      { id: "neko", name: "Neko", kind: "pixel", file: "mascots/neko/pet.json", sheet: "mascots/neko/spritesheet.webp" },
      { id: "spark", name: { "zh-CN": "星火", en: "Spark" }, kind: "vector", file: "mascots/spark.svg" },
    ],
    soundPacks: [
      {
        id: "mech",
        name: { "zh-CN": "机械青轴", en: "Mechanical" },
        dir: "sounds/mech",
        events: { complete: "done.wav", notify: "click.ogg", error: "err.mp3" },
      },
    ],
  });
  const res = validateManifest(pkg);
  assert.equal(res.ok, true, JSON.stringify(res.errors));
  assert.equal(hasDeclarativeAssets(res.app), true);
  assert.equal(isAssetOnlyManifest(res.app), true);
  assert.equal(themesOf(res.app).length, 1);
  assert.equal(mascotsOf(res.app).length, 2);
  assert.equal(soundPacksOf(res.app).length, 1);
  assert.equal(soundPacksOf(res.app)[0].events.notify, "click.ogg");
});

test("themes reject path traversal, bad extensions, duplicate ids and over-limit counts", () => {
  const escaped = validateManifest(
    assetOnlyPackage({
      themes: [{ id: "bad", name: "Bad", file: "../outside.json" }],
    }),
  );
  assert.equal(escaped.ok, false);
  assert.ok(escaped.errors.some((issue) => issue.path === "fuyu.themes[0].file" && issue.code === "path"));

  const badExt = validateManifest(
    assetOnlyPackage({
      themes: [{ id: "bad", name: "Bad", file: "themes/a.js" }],
    }),
  );
  assert.equal(badExt.ok, false);
  assert.ok(badExt.errors.some((issue) => issue.path === "fuyu.themes[0].file" && issue.code === "path"));

  const dup = validateManifest(
    assetOnlyPackage({
      themes: [
        { id: "same", name: "A", file: "themes/a.json" },
        { id: "same", name: "B", file: "themes/b.json" },
      ],
    }),
  );
  assert.equal(dup.ok, false);
  assert.ok(dup.errors.some((issue) => issue.code === "duplicate"));

  const tooMany = validateManifest(
    assetOnlyPackage({
      themes: Array.from({ length: MAX_THEMES + 1 }, (_, i) => ({
        id: `t-${i}`,
        name: `T${i}`,
        file: `themes/t-${i}.json`,
      })),
    }),
  );
  assert.equal(tooMany.ok, false);
  assert.ok(tooMany.errors.some((issue) => issue.code === "asset-limit"));
});

test("mascots enforce kind-specific extensions, safe paths and limits", () => {
  const badPixel = validateManifest(
    assetOnlyPackage({
      mascots: [{ id: "m1", name: "M1", kind: "pixel", file: "mascots/m1.png", sheet: "../escape.webp" }],
    }),
  );
  assert.equal(badPixel.ok, false);
  assert.ok(badPixel.errors.some((issue) => issue.path === "fuyu.mascots[0].file" && issue.code === "path"));
  assert.ok(badPixel.errors.some((issue) => issue.path === "fuyu.mascots[0].sheet" && issue.code === "path"));

  const badVector = validateManifest(
    assetOnlyPackage({
      mascots: [{ id: "m2", name: "M2", kind: "vector", file: "mascots/m2.json", sheet: "mascots/m2.png" }],
    }),
  );
  assert.equal(badVector.ok, false);
  assert.ok(badVector.errors.some((issue) => issue.path === "fuyu.mascots[0].file" && issue.code === "path"));
  assert.ok(badVector.errors.some((issue) => issue.path === "fuyu.mascots[0].sheet" && issue.code === "type"));

  const tooMany = validateManifest(
    assetOnlyPackage({
      mascots: Array.from({ length: MAX_MASCOTS + 1 }, (_, i) => ({
        id: `m-${i}`,
        name: `M${i}`,
        kind: "vector",
        file: `mascots/m-${i}.svg`,
      })),
    }),
  );
  assert.equal(tooMany.ok, false);
  assert.ok(tooMany.errors.some((issue) => issue.code === "asset-limit"));
});

test("soundPacks enforce safe dir/file paths, audio extensions, known events and limits", () => {
  const bad = validateManifest(
    assetOnlyPackage({
      soundPacks: [
        {
          id: "sp1",
          name: "Pack",
          dir: "../sounds",
          events: {
            unknownEvent: "a.wav",
            complete: "evil.exe",
            notify: "../leak.wav",
          },
        },
      ],
    }),
  );
  assert.equal(bad.ok, false);
  assert.ok(bad.errors.some((issue) => issue.path === "fuyu.soundPacks[0].dir" && issue.code === "path"));
  assert.ok(bad.errors.some((issue) => issue.code === "sound-event"));
  assert.ok(bad.errors.some((issue) => issue.path === "fuyu.soundPacks[0].events.complete" && issue.code === "path"));
  assert.ok(bad.errors.some((issue) => issue.path === "fuyu.soundPacks[0].events.notify" && issue.code === "path"));

  const tooMany = validateManifest(
    assetOnlyPackage({
      soundPacks: Array.from({ length: MAX_SOUND_PACKS + 1 }, (_, i) => ({
        id: `sp-${i}`,
        name: `SP${i}`,
        dir: `sounds/sp-${i}`,
        events: { notify: "a.wav" },
      })),
    }),
  );
  assert.equal(tooMany.ok, false);
  assert.ok(tooMany.errors.some((issue) => issue.code === "asset-limit"));
});
