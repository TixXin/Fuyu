import assert from "node:assert/strict";
import test from "node:test";
import { leaksIn, localPlaces, remapFlags } from "../../src/fuyu/app/packaging/paths.mjs";

const places = localPlaces({ root: "/work/fuyu", targets: "/work/fuyu/target", source: "/work/fuyu/target/source" }, {}, "/people/someone");

test("every place of this machine is remapped, the deeper ones last", () => {
  const flags = remapFlags(places);
  assert.equal(flags.length, places.length);
  assert.ok(flags.every((flag) => flag.startsWith("--remap-path-prefix=")));
  assert.ok(flags.at(-1).endsWith("=/source"));
});

test("a path is found in any case, with either slash and in two bytes a letter", () => {
  const [home] = places[0];
  const wide = Buffer.from(home.replaceAll("/", "\\").toUpperCase(), "utf16le");
  assert.deepEqual(leaksIn(Buffer.concat([Buffer.from([0, 1]), wide]), places), [home]);
  assert.ok(leaksIn(Buffer.from(`at ${home.replaceAll("\\", "/")}/x.rs`), places).includes(home));
  assert.deepEqual(leaksIn(Buffer.from("/home/x.rs /cargo/registry"), places), []);
});
