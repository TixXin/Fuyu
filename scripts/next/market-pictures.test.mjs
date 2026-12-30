import assert from "node:assert/strict";
import { generateKeyPairSync } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { readZip } from "../../packages/plugin-manifest/src/zip.mjs";
import { picturesOf } from "./market-pictures.mjs";
import { build } from "./market.mjs";

function png(width, height, more = 0) {
  const data = Buffer.alloc(24 + more);
  data.write("\x89PNG\r\n\x1a\n", "latin1");
  data.writeUInt32BE(width, 16);
  data.writeUInt32BE(height, 20);
  return data;
}

function jpeg(width, height) {
  const data = Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 17, 8, 0, 0, 0, 0, 3]);
  data.writeUInt16BE(height, 13);
  data.writeUInt16BE(width, 15);
  return data;
}

function webp(width, height) {
  const data = Buffer.alloc(30);
  data.write("RIFF", 0, "latin1");
  data.write("WEBPVP8X", 8, "latin1");
  data.writeUIntLE(width - 1, 24, 3);
  data.writeUIntLE(height - 1, 27, 3);
  return data;
}

const file = (path, data) => ({ path: `assets/market/${path}`, data });

test("pictures are read in the order of their names and what they are is read from their bytes", () => {
  const read = picturesOf([file("c.png", webp(30, 20)), file("a.png", png(640, 360)), file(".DS_Store", Buffer.from("x")), file("b.jpeg", jpeg(800, 600))]);
  assert.deepEqual(read.map(({ ending, width, height }) => [ending, width, height]), [["png", 640, 360], ["jpg", 800, 600], ["webp", 30, 20]]);
});

test("too many, too large or unreadable pictures stop the build", () => {
  assert.throws(() => picturesOf([1, 2, 3, 4].map((at) => file(`${at}.png`, png(1, 1)))), /最多 3 张/);
  assert.throws(() => picturesOf([file("a.png", png(1, 1, 1536 * 1024))]), /1\.5 MB/);
  assert.throws(() => picturesOf([file("a.png", Buffer.from("<svg/>"))]), /PNG/);
  assert.throws(() => picturesOf([file("a.png", png(0, 5))]), /宽高/);
  assert.throws(() => picturesOf([file("a.png", png(8000, 8000))]), /宽高/);
});

test("a build lists the pictures beside the package and keeps them out of it", (t) => {
  const home = mkdtempSync(join(tmpdir(), "market-pictures-"));
  t.after(() => rmSync(home, { recursive: true, force: true }));
  const plugin = join(home, "from", "b");
  mkdirSync(join(plugin, "assets", "market"), { recursive: true });
  writeFileSync(join(plugin, "plugin.toml"), 'id = "@fuyu/b"\nversion = "1.0.0"\n');
  writeFileSync(join(plugin, "assets", "icon.svg"), "<svg/>");
  writeFileSync(join(plugin, "assets", "market", "one.png"), png(640, 360));
  const pem = () => generateKeyPairSync("ed25519").privateKey.export({ format: "pem", type: "pkcs8" });
  const out = join(home, "site");
  const index = build({ from: join(home, "from"), out, packagesUrl: "https://example.com/p/", indexKey: pem(), revocationKey: pem(), commit: "0".repeat(40), say: () => {} });
  const [release] = index.plugins[0].versions;
  assert.equal(release.pictures.length, 1);
  const [picture] = release.pictures;
  assert.deepEqual([picture.url, picture.size, picture.width, picture.height], ["https://example.com/p/b-1.0.0-1.png", 24, 640, 360]);
  assert.match(picture.sha256, /^[0-9a-f]{64}$/);
  assert.ok(existsSync(join(out, "packages", "b-1.0.0-1.png")));
  const packed = readZip(readFileSync(join(out, "packages", "b-1.0.0.fuyu")), { maxFiles: 10, maxUnpackedBytes: 10_000 });
  assert.deepEqual(packed.map((one) => one.path).sort(), ["assets/icon.svg", "fuyu-signature.json", "plugin.toml"]);
});
