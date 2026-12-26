import assert from "node:assert/strict";
import test from "node:test";
import { dataFormat } from "../../src/fuyu/app/packaging/format.mjs";
import { PUBLISHED, refuseOlder } from "../../src/fuyu/app/packaging/newer.mjs";

const answering = (stable, beta) => async (url) => {
  const version = PUBLISHED.stable.includes(url) ? stable : beta;
  if (!version) throw new Error("it cannot be reached");
  return version;
};

test("a release package must be newer than everything that is published", async () => {
  await refuseOlder("1.0.0", answering("0.4.2", "v0.5.0-beta.1"));
  await assert.rejects(refuseOlder("0.4.2", answering("0.4.2", "0.4.2-beta.3")), /not newer than 0\.4\.2,.*stable/);
  await assert.rejects(refuseOlder("0.5.0", answering("0.4.2", "0.6.0-beta.1")), /not newer than 0\.6\.0-beta\.1.*beta/);
  await assert.rejects(refuseOlder("0.5.0-beta.1", answering("0.5.0", "0.5.0-beta.1")), /stable/);
});

test("no release package is made when a channel cannot be asked", async () => {
  await assert.rejects(refuseOlder("9.0.0", answering("0.4.2", null)), /published beta version could not be read/);
  await assert.rejects(refuseOlder("9.0.0", answering(null, "0.4.2")), /published stable version could not be read/);
  await refuseOlder("9.0.0", async (url) => {
    if (url.startsWith("https://fuyu.tix.xin/")) throw new Error("down");
    return "0.4.2";
  });
});

test("the packaging can read the form of the data it asks about", () => {
  assert.ok(dataFormat() >= 1);
  assert.equal(dataFormat("pub const DATA_FORMAT: u32 = 7;\n"), 7);
  assert.throws(() => dataFormat(""));
});
