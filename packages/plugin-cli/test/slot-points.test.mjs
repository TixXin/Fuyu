import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { ISSUE_CODES, check } from "../src/index.mjs";
import { previewHtml } from "../src/preview.mjs";
import { editJson } from "./helpers.mjs";

const HELLO = fileURLToPath(new URL("./fixtures/hello", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "plugin-cli-slot-points-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
let seq = 0;

function makeWorkspace(name) {
  const dir = join(scratch, `${++seq}-${name}`);
  mkdirSync(dir, { recursive: true });
  return dir;
}

function cloneHello(targetDir, mutatePkg, extraFiles = {}) {
  cpSync(HELLO, targetDir, { recursive: true });
  editJson(join(targetDir, "package.json"), mutatePkg);
  for (const [rel, content] of Object.entries(extraFiles)) {
    writeFileSync(join(targetDir, rel), content);
  }
  return targetDir;
}

test("fuyu-plugin check validates host slotPoints, resolves contributor non-builtin slots via requires/enhances, and previews ctx.slots.define", async () => {
  const ws = makeWorkspace("pair");
  const hostDir = cloneHello(
    join(ws, "deck"),
    (pkg) => {
      pkg.name = "@someone/deck";
      pkg.repository = "github:someone/deck";
      pkg.engines.fuyu = ">=0.3.19-beta.7";
      pkg.fuyu.slots = ["island.page/v1"];
      pkg.fuyu.slotPoints = {
        "someone.cards/v1": {
          surface: "island",
          kind: "list",
          perPlugin: 4,
          accepts: ["view", "react"],
          props: ["cardId"],
          permission: "system:read",
        },
      };
    },
    {
      "src/island.tsx": `export default function apply(ctx: any) {
  const cards = ctx.slots.define("someone.cards/v1");
  ctx.slots.add("island.page/v1", {
    id: "deck",
    title: { "zh-CN": "卡组", en: "Deck" },
    component: () => <div><cards.Slot props={{ cardId: "c1" }} /></div>,
  });
}
`,
    },
  );

  const hostRes = await check(hostDir);
  assert.equal(hostRes.ok, true, JSON.stringify(hostRes.errors));
  const preview = await previewHtml(hostDir);
  assert.equal(preview.island, true);
  assert.equal(
    preview.warnings.some((w) => w.code === "preview:island"),
    false,
    JSON.stringify(preview.warnings),
  );

  const goodContribDir = cloneHello(
    join(ws, "card"),
    (pkg) => {
      pkg.name = "@bob/card";
      pkg.repository = "github:bob/card";
      pkg.engines.fuyu = ">=0.3.19-beta.7";
      pkg.fuyu.enhances = { "@someone/deck": "^0.1.0" };
      pkg.fuyu.permissions = ["system:read"];
      pkg.fuyu.slots = ["someone.cards/v1"];
    },
    {
      "src/island.tsx": `export default function apply(ctx: any) {
  ctx.slots.add("someone.cards/v1", { id: "bob-card", component: () => <span>Bob</span> });
}
`,
    },
  );
  const contribRes = await check(goodContribDir);
  assert.equal(contribRes.ok, true, JSON.stringify(contribRes.errors));

  const missingPermDir = cloneHello(
    join(ws, "card-no-perm"),
    (pkg) => {
      pkg.name = "@bob/card-no-perm";
      pkg.repository = "github:bob/card-no-perm";
      pkg.engines.fuyu = ">=0.3.19-beta.7";
      pkg.fuyu.requires = { "@someone/deck": "^0.1.0" };
      pkg.fuyu.slots = ["someone.cards/v1"];
    },
    {
      "src/island.tsx": `export default function apply(ctx: any) {
  ctx.slots.add("someone.cards/v1", { id: "bob-card", component: () => <span>Bob</span> });
}
`,
    },
  );
  const permRes = await check(missingPermDir);
  assert.equal(permRes.ok, false);
  assert.ok(permRes.errors.some((e) => e.code === "slot-point-permission"), JSON.stringify(permRes.errors));
});

test("fuyu-plugin check reports scope conflict, unknown non-builtin slots, engines floor, and cyclic dependencies with documented ISSUE_CODES", async () => {
  const ws = makeWorkspace("errors");

  const badHost = cloneHello(join(ws, "bad-host"), (pkg) => {
    pkg.name = "@someone/bad-host";
    pkg.repository = "github:someone/bad-host";
    pkg.engines.fuyu = ">=0.3.17";
    pkg.fuyu.slotPoints = {
      "other.stolen/v1": { surface: "island" },
    };
  });
  const badHostRes = await check(badHost);
  assert.equal(badHostRes.ok, false);
  assert.ok(badHostRes.errors.some((e) => e.code === "slot-point-scope"));

  const lowEngineHost = cloneHello(join(ws, "low-engine"), (pkg) => {
    pkg.name = "@someone/low-engine";
    pkg.repository = "github:someone/low-engine";
    pkg.engines.fuyu = ">=0.3.17";
    pkg.fuyu.slotPoints = {
      "someone.cards/v1": { surface: "island" },
    };
  });
  const lowEngineRes = await check(lowEngineHost);
  assert.equal(lowEngineRes.ok, false);
  assert.ok(lowEngineRes.errors.some((e) => e.code === "engines-too-low"), JSON.stringify(lowEngineRes.errors));

  const unknownSlotDir = cloneHello(
    join(ws, "unknown-slot"),
    (pkg) => {
      pkg.name = "@bob/unknown";
      pkg.repository = "github:bob/unknown";
      pkg.engines.fuyu = ">=0.3.19-beta.7";
      pkg.fuyu.enhances = { "@someone/low-engine": "^0.1.0" };
      pkg.fuyu.slots = ["someone.nonexistent/v1"];
    },
    {
      "src/island.tsx": `export default function apply(ctx: any) {
  ctx.slots.add("someone.nonexistent/v1", { id: "x", component: () => null });
}
`,
    },
  );
  const unknownRes = await check(unknownSlotDir);
  assert.equal(unknownRes.ok, false);
  assert.ok(unknownRes.errors.some((e) => e.code === "unknown-slot"));

  const cycleADir = cloneHello(join(ws, "cycle-a"), (pkg) => {
    pkg.name = "@alice/cycle-a";
    pkg.repository = "github:alice/cycle-a";
    pkg.engines.fuyu = ">=0.3.19-beta.7";
    pkg.fuyu.requires = { "@bob/cycle-b": "^0.1.0" };
  });
  cloneHello(join(ws, "cycle-b"), (pkg) => {
    pkg.name = "@bob/cycle-b";
    pkg.repository = "github:bob/cycle-b";
    pkg.engines.fuyu = ">=0.3.19-beta.7";
    pkg.fuyu.requires = { "@alice/cycle-a": "^0.1.0" };
  });
  const cycleRes = await check(cycleADir);
  assert.equal(cycleRes.ok, false);
  assert.ok(cycleRes.errors.some((e) => e.code === "cyclic-dependency"), JSON.stringify(cycleRes.errors));

  for (const res of [badHostRes, lowEngineRes, unknownRes, cycleRes]) {
    for (const issue of [...res.errors, ...res.warnings]) {
      assert.ok(Object.hasOwn(ISSUE_CODES, issue.code), `${issue.code}: ${issue.message}`);
    }
  }
});
