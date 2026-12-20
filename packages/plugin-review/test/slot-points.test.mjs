import assert from "node:assert/strict";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { review } from "../src/index.mjs";

const fixtures = fileURLToPath(new URL("./fixtures/", import.meta.url));
const baseFixture = join(fixtures, "weather-1.0.0");
const scratch = mkdtempSync(join(tmpdir(), "plugin-review-slots-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function makeVariant(name, mutate) {
  const dir = join(scratch, name);
  cpSync(baseFixture, dir, { recursive: true });
  const file = join(dir, "package.json");
  const pkg = JSON.parse(readFileSync(file, "utf8"));
  mutate(pkg, dir);
  writeFileSync(file, `${JSON.stringify(pkg, null, 2)}\n`);
  return dir;
}

test("plugin-review tracks valid fuyu.slotPoints changes as yellow and summarizes slotPoints", () => {
  const validDir = makeVariant("valid-slot-points", (pkg) => {
    pkg.name = "@alice/weather";
    pkg.repository = "github:alice/weather";
    pkg.fuyu.slotPoints = {
      "alice.cards/v1": {
        surface: "desktop",
        kind: "list",
        perPlugin: 4,
        accepts: ["view", "react"],
        props: ["size", "width"],
        permission: null,
      },
    };
  });
  const report = review({ oldDir: baseFixture, newDir: validDir });
  assert.equal(report.tier, "yellow");
  assert.deepEqual(report.summary.manifest.slotPoints, ["alice.cards/v1"]);
  assert.ok(report.findings.some((f) => f.tier === "yellow" && f.check === "manifest" && f.detail === "alice.cards/v1"));
});

test("plugin-review flags invalid slotPoints, scope conflict, unknown non-builtin slot, and cyclic dependency as red", () => {
  const scopeConflict = makeVariant("scope-conflict", (pkg) => {
    pkg.name = "@alice/weather";
    pkg.repository = "github:alice/weather";
    pkg.fuyu.slotPoints = {
      "bob.cards/v1": { surface: "island" },
    };
  });
  const scopeReport = review({ oldDir: baseFixture, newDir: scopeConflict });
  assert.equal(scopeReport.tier, "red");
  assert.ok(scopeReport.findings.some((f) => f.tier === "red" && f.check === "manifest" && f.detail?.includes("bob.cards/v1")));

  const badSpec = makeVariant("bad-spec", (pkg) => {
    pkg.name = "@alice/weather";
    pkg.repository = "github:alice/weather";
    pkg.fuyu.slotPoints = {
      "alice.cards/v1": { surface: "invalid-surface", props: ["__proto__"] },
    };
  });
  const badSpecReport = review({ oldDir: baseFixture, newDir: badSpec });
  assert.equal(badSpecReport.tier, "red");

  const unknownSlot = makeVariant("unknown-slot", (pkg) => {
    pkg.name = "@alice/weather";
    pkg.repository = "github:alice/weather";
    pkg.fuyu.slots = ["bob.unknown/v1"];
  });
  const unknownReport = review({ oldDir: baseFixture, newDir: unknownSlot });
  assert.equal(unknownReport.tier, "red");
  assert.ok(unknownReport.findings.some((f) => f.tier === "red" && f.check === "manifest" && f.detail?.includes("bob.unknown/v1")));

  const cycleA = makeVariant("cycle-a", (pkg) => {
    pkg.name = "@alice/cycle-a";
    pkg.repository = "github:alice/cycle-a";
    pkg.fuyu.requires = { "@bob/cycle-b": "^1.0.0" };
  });
  makeVariant("cycle-b", (pkg) => {
    pkg.name = "@bob/cycle-b";
    pkg.repository = "github:bob/cycle-b";
    pkg.fuyu.requires = { "@alice/cycle-a": "^1.0.0" };
  });
  const cycleReport = review({ oldDir: baseFixture, newDir: cycleA });
  assert.equal(cycleReport.tier, "red");
  assert.ok(cycleReport.findings.some((f) => f.tier === "red" && f.check === "manifest" && /循环依赖|cycle/i.test(f.message)));
});
