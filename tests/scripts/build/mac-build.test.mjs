import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { gzipSync } from "node:zlib";
import { macArchiveProblem, macArtifact, macFiles, signerArgs } from "../../../scripts/release/mac-build.mjs";

test("the macOS build hands over an app archive, its signature and a dmg named by version", () => {
  assert.equal(macArtifact("0.3.9"), "fuyu-macos-0.3.9");
  const files = macFiles("out", "0.3.9");
  assert.equal(files.archive, join("out", "Fuyu_0.3.9_aarch64.app.tar.gz"));
  assert.equal(files.signature, join("out", "Fuyu_0.3.9_aarch64.app.tar.gz.sig"));
  assert.equal(files.dmg, join("out", "Fuyu_0.3.9_aarch64.dmg"));
  assert.equal(macArtifact("0.3.9", "x64"), "fuyu-macos-x64-0.3.9");
  assert.equal(macFiles("out", "0.3.9", "x64").dmg, join("out", "Fuyu_0.3.9_x64.dmg"));
});

test("a key file is passed with -f and dropped from the environment, key text stays in the environment", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-signer-"));
  const key = join(dir, "fuyu.key");
  writeFileSync(key, "secret");
  const fromFile = signerArgs({ TAURI_SIGNING_PRIVATE_KEY: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "pw" }, "a.tar.gz", "0.4.0");
  assert.deepEqual(fromFile.args, ["tauri", "signer", "sign", "-f", key, "--app-version", "0.4.0", "a.tar.gz"]);
  assert.equal(fromFile.env.TAURI_SIGNING_PRIVATE_KEY, undefined);
  assert.equal(fromFile.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD, "pw");
  const fromText = signerArgs({ TAURI_SIGNING_PRIVATE_KEY: "dW50cnVzdGVk" }, "a.tar.gz", "0.4.0-beta.3");
  assert.deepEqual(fromText.args, ["tauri", "signer", "sign", "--app-version", "0.4.0-beta.3", "a.tar.gz"]);
  assert.throws(() => signerArgs({ TAURI_SIGNING_PRIVATE_KEY: "dW50cnVzdGVk" }, "a.tar.gz"), /no version to bind/);
  assert.equal(fromText.env.TAURI_SIGNING_PRIVATE_KEY, "dW50cnVzdGVk");
});

function tarBlock({ name, type = "0", data = Buffer.alloc(0) }) {
  const header = Buffer.alloc(512);
  header.write(name, 0, 100, "utf8");
  header.write("0000755\0", 100, 8, "ascii");
  header.write("0000000\0", 108, 8, "ascii");
  header.write("0000000\0", 116, 8, "ascii");
  header.write(`${data.length.toString(8).padStart(11, "0")}\0`, 124, 12, "ascii");
  header.write("00000000000\0", 136, 12, "ascii");
  header.fill(0x20, 148, 156);
  header.write(type, 156, 1, "ascii");
  header.write("ustar\0", 257, 6, "ascii");
  header.write("00", 263, 2, "ascii");
  let sum = 0;
  for (let i = 0; i < 512; i += 1) sum += header[i];
  header.write(`${sum.toString(8).padStart(6, "0")}\0 `, 148, 8, "ascii");
  const pad = (512 - (data.length % 512)) % 512;
  return Buffer.concat([header, data, Buffer.alloc(pad)]);
}

function writeTarGz(file, entries) {
  const blocks = entries.flatMap((entry) => {
    if (entry.paxPath) {
      const payload = `path=${entry.paxPath}\n`;
      let total = Buffer.byteLength(payload) + 2;
      while (total !== Buffer.byteLength(`${total} ${payload}`)) total = Buffer.byteLength(`${total} ${payload}`);
      const paxData = Buffer.from(`${total} ${payload}`, "utf8");
      return [tarBlock({ name: "PaxHeader", type: "x", data: paxData }), tarBlock({ name: "truncated", type: entry.type ?? "0", data: entry.data ?? Buffer.alloc(0) })];
    }
    return [tarBlock(entry)];
  });
  writeFileSync(file, gzipSync(Buffer.concat([...blocks, Buffer.alloc(1024)])));
}

test("macArchiveProblem accepts a clean bundle and refuses AppleDouble metadata, unexpected roots or a missing binary", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-mac-archive-"));
  try {
    const clean = join(dir, "clean.app.tar.gz");
    writeTarGz(clean, [
      { name: "Fuyu.app/", type: "5" },
      { name: "Fuyu.app/Contents/MacOS/fuyu", data: Buffer.from("bin") },
      { paxPath: `Fuyu.app/Contents/Resources/${"a".repeat(120)}.txt`, data: Buffer.from("long") },
    ]);
    assert.equal(macArchiveProblem(clean), null);

    const nextClean = join(dir, "next.app.tar.gz");
    writeTarGz(nextClean, [
      { name: "Fuyu Next.app/", type: "5" },
      { name: "Fuyu Next.app/Contents/MacOS/fuyu-next", data: Buffer.from("bin") },
    ]);
    assert.equal(macArchiveProblem(nextClean, { appName: "Fuyu Next.app", binary: "Contents/MacOS/fuyu-next" }), null);

    const topAppleDouble = join(dir, "top-ad.app.tar.gz");
    writeTarGz(topAppleDouble, [
      { name: "._Fuyu.app", data: Buffer.from("ad") },
      { name: "Fuyu.app/Contents/MacOS/fuyu", data: Buffer.from("bin") },
    ]);
    assert.match(macArchiveProblem(topAppleDouble), /macOS metadata entry "\._Fuyu\.app"/);

    const nestedAppleDouble = join(dir, "nested-ad.app.tar.gz");
    writeTarGz(nestedAppleDouble, [
      { name: "Fuyu.app/Contents/._Info.plist", data: Buffer.from("ad") },
      { name: "Fuyu.app/Contents/MacOS/fuyu", data: Buffer.from("bin") },
    ]);
    assert.match(macArchiveProblem(nestedAppleDouble), /macOS metadata entry "Fuyu\.app\/Contents\/\._Info\.plist"/);

    const strayRoot = join(dir, "stray.app.tar.gz");
    writeTarGz(strayRoot, [
      { name: "Other.app/Contents/MacOS/fuyu", data: Buffer.from("bin") },
      { name: "Fuyu.app/Contents/MacOS/fuyu", data: Buffer.from("bin") },
    ]);
    assert.match(macArchiveProblem(strayRoot), /unexpected top-level entry "Other\.app\/Contents\/MacOS\/fuyu"/);

    const noBinary = join(dir, "nobin.app.tar.gz");
    writeTarGz(noBinary, [{ name: "Fuyu.app/Contents/Info.plist", data: Buffer.from("plist") }]);
    assert.match(macArchiveProblem(noBinary), /does not hold Fuyu\.app\/Contents\/MacOS\/fuyu/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
