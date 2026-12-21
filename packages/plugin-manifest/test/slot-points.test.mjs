import assert from "node:assert/strict";
import { test } from "node:test";
import { canDeclareSlotPoint, LEGACY_SLOT_OWNERS, MAX_SLOT_POINTS, manifestSchema, slotPointsOf, validateManifest } from "../src/index.mjs";
import { withApp } from "./fixtures.mjs";

function codes(result) {
  return result.errors.map((issue) => issue.code);
}

test("fuyu.slotPoints accepts valid scoped definitions and legacy foundation grants", () => {
  const thirdParty = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = {
      "alice.cards/v1": {
        surface: "plugin-window",
        kind: "list",
        perPlugin: 6,
        accepts: ["view", "react"],
        meta: {
          type: "object",
          properties: {
            sizes: { type: "array", items: { type: "string" } },
          },
        },
        props: ["cardId", "size", "width", "height", "visible"],
        permission: null,
      },
    };
  });
  const res = validateManifest(thirdParty);
  assert.equal(res.ok, true, JSON.stringify(res.errors));
  const points = slotPointsOf(res.app);
  assert.deepEqual(points["alice.cards/v1"], {
    surface: "plugin-window",
    kind: "list",
    perPlugin: 6,
    accepts: ["view", "react"],
    meta: {
      type: "object",
      properties: {
        sizes: { type: "array", items: { type: "string" } },
      },
    },
    props: ["cardId", "size", "width", "height", "visible"],
    permission: null,
  });

  const foundation = withApp((app, root) => {
    root.name = "@fuyu/base-desktop-widgets";
    root.repository = "github:TixXin/fuyu";
    app.provides = [];
    app.slotPoints = {
      "desktop.widget/v1": {
        surface: "desktop",
        kind: "list",
        perPlugin: 8,
        accepts: ["view", "react"],
        meta: { type: "object", properties: { sizes: { type: "array" } } },
        props: ["instanceId", "size", "width", "height", "visible", "config"],
        permission: "desktop:bounds",
      },
    };
  });
  const foundationRes = validateManifest(foundation, { official: true });
  assert.equal(foundationRes.ok, true, JSON.stringify(foundationRes.errors));
  assert.equal(slotPointsOf(foundationRes.app)["desktop.widget/v1"].permission, "desktop:bounds");
  assert.ok(LEGACY_SLOT_OWNERS["desktop.widget/v1"].includes("@fuyu/base-desktop-widgets"));

  const schema = manifestSchema();
  assert.equal(schema.properties.fuyu.properties.slotPoints.type, "object");
});

test("fuyu.slotPoints blocks third-party cross-scope, core, or legacy slot takeover even with replaces", () => {
  const stealLegacy = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.replaces = ["desktop.widget/v1"];
    app.slotPoints = {
      "desktop.widget/v1": { surface: "desktop" },
    };
  });
  assert.ok(codes(validateManifest(stealLegacy)).includes("slot-point-scope"));

  const stealCore = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = {
      "island.page/v1": { surface: "island" },
    };
  });
  assert.ok(codes(validateManifest(stealCore)).includes("slot-point-scope"));

  const crossScope = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = {
      "bob.cards/v1": { surface: "plugin-window" },
    };
  });
  assert.ok(codes(validateManifest(crossScope)).includes("slot-point-scope"));

  const wrongOfficial = withApp((app, root) => {
    root.name = "@fuyu/weather";
    root.repository = "github:TixXin/fuyu";
    app.provides = [];
    app.slotPoints = {
      "desktop.widget/v1": { surface: "desktop" },
    };
  });
  assert.ok(codes(validateManifest(wrongOfficial, { official: true })).includes("slot-point-scope"));
  assert.equal(validateManifest(stealCore, { builtin: true }).ok, true);
});

test("fuyu.slotPoints validates names, limits, surface, accepts, meta schema, props allowlist, and permission", () => {
  const badName = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = { BadSlot: { surface: "island" } };
  });
  assert.ok(codes(validateManifest(badName)).includes("slot-point-name"));

  const tooMany = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = Object.fromEntries(Array.from({ length: MAX_SLOT_POINTS + 1 }, (_, i) => [`alice.s${i}/v1`, { surface: "island" }]));
  });
  assert.ok(codes(validateManifest(tooMany)).includes("slot-point-limit"));

  const missingSurface = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = { "alice.cards/v1": {} };
  });
  assert.ok(codes(validateManifest(missingSurface)).includes("required"));

  const badSurface = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = { "alice.cards/v1": { surface: "browser" } };
  });
  assert.ok(codes(validateManifest(badSurface)).includes("slot-point-surface"));

  const badAccepts = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = { "alice.cards/v1": { surface: "island", accepts: ["iframe"] } };
  });
  assert.ok(codes(validateManifest(badAccepts)).includes("slot-point-accepts"));

  const badSchema = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = { "alice.cards/v1": { surface: "island", meta: { type: "object", $ref: "#/x" } } };
  });
  assert.ok(codes(validateManifest(badSchema)).includes("slot-point-schema"));

  const badProps = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = { "alice.cards/v1": { surface: "island", props: ["__proto__", "good"] } };
  });
  assert.ok(codes(validateManifest(badProps)).includes("slot-point-props"));

  const badPermission = withApp((app, root) => {
    root.name = "@alice/deck";
    root.repository = "github:alice/deck";
    app.provides = [];
    app.slotPoints = { "alice.cards/v1": { surface: "island", permission: "root:all" } };
  });
  assert.ok(codes(validateManifest(badPermission)).includes("slot-point-permission"));
});

test("S1: host surface scopes are reserved in plugin names and cannot claim built-in, host-scoped, or unscoped slotPoints", () => {
  const hostAttacks = [
    ["@settings/x", "github:settings/x", "settings.layout/v1", "settings"],
    ["@settings/x", "github:settings/x", "settings.custom/v1", "settings"],
    ["@island/x", "github:island/x", "island.alert/v1", "island"],
    ["@island/x", "github:island/x", "island.anything/v1", "island"],
    ["@plugin-window/x", "github:plugin-window/x", "plugin-window.view/v1", "plugin-window"],
    ["@desktop/x", "github:desktop/x", "desktop.widget/v1", "desktop"],
    ["@side-dock/x", "github:side-dock/x", "side-dock.action/v1", "side-dock"],
    ["@clipboard/x", "github:clipboard/x", "clipboard.item/v1", "clipboard"],
    ["@tray-menu/x", "github:tray-menu/x", "tray-menu.card/v1", "island"],
    ["@builtin/x", "github:builtin/x", "builtin.core/v1", "island"],
  ];

  for (const [pkgName, repo, slotName, surface] of hostAttacks) {
    assert.equal(canDeclareSlotPoint(pkgName, slotName), false, `${pkgName} must not own ${slotName}`);
    assert.equal(canDeclareSlotPoint(pkgName, slotName, { official: true }), false, `${pkgName} must not own ${slotName} even with official`);
    const manifest = withApp((app, root) => {
      root.name = pkgName;
      root.repository = repo;
      app.provides = [];
      app.slotPoints = { [slotName]: { surface } };
    });
    const result = validateManifest(manifest);
    assert.equal(result.ok, false, `${pkgName} -> ${slotName} should fail validation`);
    assert.ok(codes(result).includes("name-reserved"), `${pkgName} must fail with name-reserved: ${JSON.stringify(result.errors)}`);
    assert.ok(codes(result).includes("slot-point-scope"), `${pkgName} -> ${slotName} must fail with slot-point-scope: ${JSON.stringify(result.errors)}`);
  }

  assert.equal(canDeclareSlotPoint("@alice/deck", "unscoped/v1"), false);
  assert.equal(canDeclareSlotPoint("@alice/deck", "alice-extra.cards/v1"), false);
  assert.equal(canDeclareSlotPoint("@alice-extra/deck", "alice.cards/v1"), false);
  assert.equal(canDeclareSlotPoint("builtin-settings", "settings.layout/v1", { builtin: true }), true);
});
