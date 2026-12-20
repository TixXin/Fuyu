import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { PERMISSIONS } from "../../plugin-manifest/src/manifest.mjs";
import { review } from "../src/review.mjs";

function makePluginDir(t, { permissions = [], code = "export function apply() {}\n" } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "plugin-review-perms-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(
    join(dir, "package.json"),
    JSON.stringify({
      name: "@ann/probe",
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/probe",
      engines: { fuyu: ">=0.3.18" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "探测", en: "Probe" },
        description: { "zh-CN": "测试", en: "Test" },
        icon: "icon.svg",
        categories: ["utilities"],
        host: "host.mjs",
        ...(permissions.length ? { permissions } : {}),
      },
    }),
  );
  writeFileSync(join(dir, "icon.svg"), "<svg/>");
  writeFileSync(join(dir, "host.mjs"), code);
  return dir;
}

test("every permission in @fuyu/plugin-manifest PERMISSIONS has an explicit review rule in @fuyu/plugin-review", (t) => {
  for (const permission of PERMISSIONS) {
    const dir = makePluginDir(t, { permissions: [permission] });
    const result = review({ newDir: dir });
    const matched = result.findings.find((finding) => finding.detail === permission && (finding.tier === "yellow" || finding.tier === "red"));
    assert.ok(matched, `missing review finding for permission "${permission}"`);
  }
});

test("any plugin code attempting to touch kernel-only ctx.rust is flagged red in @fuyu/plugin-review", (t) => {
  for (const snippet of [
    'export const apply = (ctx) => ctx.rust.call("app.version");\n',
    'export const apply = (ctx) => ctx?.rust?.on("settings.changed", () => {});\n',
    'export const apply = (ctx) => { const b = ctx.rust; return b.call("app.version"); };\n',
    'export const apply = (ctx) => Reflect.get(ctx, "rust").call("app.version");\n',
  ]) {
    const dir = makePluginDir(t, { code: snippet });
    const result = review({ newDir: dir });
    assert.equal(result.tier, "red", snippet);
    assert.ok(result.findings.some((finding) => finding.tier === "red" && finding.kind === "ctx-rust"), JSON.stringify(result.findings));
  }
});
