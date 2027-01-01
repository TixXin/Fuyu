import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { damagedAsset } from "../../../scripts/release/next/assets.mjs";
import { nextPins, planProblem, SOURCES } from "../../../scripts/release/next-page/plan.mjs";
import { archiveOf, folderOf, LICENSES, pack, pinOf, programIn, protocolIn, versionIn } from "../../../src/fuyu/app/packaging/page/archive.mjs";
import { licenseText, usedPackages } from "../../../src/fuyu/app/packaging/page/licenses.mjs";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8").replace(/\r\n/g, "\n");

function programFor(target) {
  const program = Buffer.alloc(128);
  if (target.startsWith("win-")) {
    program.write("MZ");
    program.writeUInt32LE(72, 60);
    program.writeUInt32LE(0x4550, 72);
    program.writeUInt16LE(0x8664, 76);
  } else {
    program.writeUInt32LE(0xfeedfacf);
    program.writeUInt32LE(0x0100000c, 4);
  }
  return program;
}

function packed(home, target, program = programFor(target)) {
  const folder = join(home, folderOf("1.2.3", target));
  const file = join(folder, programIn(target));
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, program);
  writeFileSync(join(folder, LICENSES), "text");
  const out = join(home, archiveOf("1.2.3", target));
  pack(folder, target, out);
  return out;
}

test("both ends of the page program speak the same protocol and have a plain version", () => {
  assert.equal(protocolIn(read(SOURCES.page)), protocolIn(read(SOURCES.host)));
  assert.match(versionIn(read(SOURCES.manifest)), /^\d+\.\d+\.\d+$/);
});

test("what Fuyu looks for is what is packed", (t) => {
  const home = mkdtempSync(join(tmpdir(), "fuyu-page-"));
  t.after(() => rmSync(home, { recursive: true, force: true }));
  for (const target of ["win-x64", "darwin-arm64"]) {
    const pin = pinOf(packed(home, target), "1.2.3", target);
    assert.equal(pin.target, target);
    assert.ok(pin.size > 0 && /^[0-9a-f]{64}$/.test(pin.sha256) && pin.sha256 !== pin.programSha256);
    assert.throws(() => pinOf(join(home, archiveOf("1.2.3", target)), "1.2.4", target));
  }
  assert.throws(() => pinOf(packed(home, "win-x64", programFor("darwin-arm64")), "1.2.3", "win-x64"));
});

test("only a newer program that speaks Fuyu's protocol is published, and the last one stays to go back to", () => {
  const pin = (version, protocol = 1) => ({ version, protocol, packages: [] });
  const given = { version: "0.2.0", protocol: 1, hostProtocol: 1, pins: [pin("0.1.0")] };
  assert.equal(planProblem(given), null);
  assert.match(planProblem({ ...given, hostProtocol: 2 }), /protocol/);
  assert.match(planProblem({ ...given, version: "0.1.0" }), /not newer/);
  assert.deepEqual(nextPins([pin("0.2.0"), pin("0.1.0")], pin("0.3.0")).map((one) => one.version), ["0.3.0", "0.2.0"]);
  assert.deepEqual(nextPins([pin("0.2.0")], pin("0.3.0", 2)).map((one) => one.version), ["0.3.0"]);
});

test("an asset GitHub did not store whole stops the release", () => {
  const remote = { assets: [{ name: "a.zip", state: "uploaded", digest: "sha256:1" }] };
  assert.equal(damagedAsset(remote, ["/x/a.zip"], () => "1"), undefined);
  assert.equal(damagedAsset(remote, ["/x/a.zip"], () => "2"), "/x/a.zip");
  assert.equal(damagedAsset(remote, ["/x/b.zip"], () => "1"), "/x/b.zip");
});

test("the licenses list what is built in and not what only builds it", () => {
  const dep = (pkg, kind) => ({ pkg, dep_kinds: [{ kind }] });
  const metadata = {
    resolve: { root: "own", nodes: [{ id: "own", deps: [dep("b", null), dep("builder", "build")] }, { id: "b", deps: [dep("a", null)] }, { id: "a", deps: [] }, { id: "builder", deps: [] }] },
    packages: ["own", "b", "a", "builder"].map((name) => ({ id: name, name, version: "1.0.0", license: "MIT" })),
  };
  const used = usedPackages(metadata);
  assert.deepEqual(used.map((one) => one.name), ["a", "b"]);
  const text = licenseText(used, () => ["Same text\r\n"]);
  assert.equal(text.match(/Same text/g).length, 1);
  assert.ok(text.includes("a 1.0.0 (MIT)\nb 1.0.0 (MIT)\n\nSame text"));
});
