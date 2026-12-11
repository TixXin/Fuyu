import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { review } from "../../../packages/plugin-review/src/index.mjs";

const scratch = mkdtempSync(join(tmpdir(), "computer-control-review-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function controlTier(name) {
  const dir = join(scratch, name.replace(/[@/]/g, "_"));
  mkdirSync(join(dir, "src"), { recursive: true });
  const manifest = {
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    engines: { fuyu: ">=0.3.11" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": "桌面", en: "Desktop" },
      description: { "zh-CN": "桌面", en: "Desktop" },
      host: "src/host.ts",
      permissions: ["computer:read", "computer:control"],
    },
  };
  writeFileSync(join(dir, "package.json"), JSON.stringify(manifest, null, 2));
  writeFileSync(join(dir, "src", "host.ts"), "export function apply() {}\n");
  const findings = review({ newDir: dir }).findings.filter((finding) => finding.kind === "computer-control");
  assert.equal(findings.length, 1);
  return findings[0].tier;
}

test("computer:control is yellow only for the official mobile bridge and red for everyone else", () => {
  assert.equal(controlTier("@fuyu/mobile-bridge"), "yellow");
  assert.equal(controlTier("@fuyu/weather"), "red");
  assert.equal(controlTier("@ann/mobile-bridge"), "red");
  assert.equal(controlTier("mobile-bridge"), "red");
});
