import assert from "node:assert/strict";
import { generateKeyPairSync } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { packageDigest } from "../../packages/plugin-manifest/src/package.mjs";
import { verifyDigestSignature } from "../../packages/plugin-manifest/src/signature.mjs";
import { readZip } from "../../packages/plugin-manifest/src/zip.mjs";
import { publicKeyOf } from "../../packages/plugin-market/src/keys.mjs";
import { indexAfter, packed, releaseOf } from "./market.mjs";

const options = { packagesUrl: "https://example.com/packages", now: 0, commit: "0".repeat(40) };

test("each release names its runtime and only a missing field defaults to Rust", () => {
  const release = (fields) => releaseOf({ manifest: { id: "@a/b", version: "1.0.0", ...fields }, bytes: Buffer.from("a") }, options);
  assert.equal(release({}).runtime, "rust");
  assert.equal(release({ runtime: "rust" }).runtime, "rust");
  assert.equal(release({ runtime: "node" }).runtime, "node");
  for (const runtime of ["", "Node", "python", null, 1]) {
    assert.throws(() => release({ runtime }), /runtime.*rust.*node/);
  }
  const reissue = (version) => indexAfter(null, { now: 0, revokedSerial: 1, plugins: [{ versions: [version] }] });
  assert.deepEqual(reissue({ version: "1.0.0" }).plugins[0].versions, [{ version: "1.0.0" }]);
  assert.throws(() => reissue({ runtime: "unknown" }), /runtime/);
});

test("the package signature covers the runtime in plugin.toml", (t) => {
  const folder = mkdtempSync(join(tmpdir(), "market-runtime-"));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const key = generateKeyPairSync("ed25519").privateKey;
  const manifest = (runtime) => Buffer.from(`id = "@a/b"\nversion = "1.0.0"\nruntime = "${runtime}"\n`);
  const path = join(folder, "plugin.toml");
  writeFileSync(path, manifest("ruby"));
  assert.throws(() => packed(folder, key), /runtime.*ruby/);
  writeFileSync(path, manifest("node"));
  const bundle = packed(folder, key);
  assert.equal(releaseOf(bundle, options).runtime, "node");
  const files = readZip(bundle.bytes, { maxFiles: 10, maxUnpackedBytes: 10_000 });
  const signature = JSON.parse(files.find((file) => file.path === "fuyu-signature.json").data);
  const verify = () => verifyDigestSignature(signature.signatures[0], {
    role: "market", name: "@a/b", version: "1.0.0", digest: packageDigest(files),
  }, [publicKeyOf(key)]);
  assert.ok(verify());
  files.find((file) => file.path === "plugin.toml").data = manifest("rust");
  assert.ok(!verify());
});

test("a release is listed for the systems plugin.toml names unless the release file says otherwise", () => {
  const release = (fields, about) => releaseOf({ manifest: { id: "@a/b", version: "1.0.0", ...fields }, bytes: Buffer.from("a") }, { ...options, about });
  assert.deepEqual(release({}).systems, []);
  assert.deepEqual(release({ systems: ["windows"] }).systems, ["windows"]);
  assert.deepEqual(release({ systems: ["windows"] }, { systems: ["macos"] }).systems, ["macos"]);
});
