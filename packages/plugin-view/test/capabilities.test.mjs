import assert from "node:assert/strict";
import { test } from "node:test";
import {
  SURFACE_CAPABILITIES,
  VIEW_SURFACES,
  adaptViewForSurface,
  controlsBlock,
  createViewDocument,
  detailBlock,
  formBlock,
  gridBlock,
  listBlock,
  metricBlock,
  stackBlock,
  validateViewDocument,
  viewAction,
} from "../src/index.mjs";

test("SURFACE_CAPABILITIES defines all 6 standard renderer profiles", () => {
  assert.deepEqual(VIEW_SURFACES, ["command-palette", "tray", "mobile", "island-gpui", "desktop-card", "macos-widget"]);
  for (const id of VIEW_SURFACES) {
    assert.equal(SURFACE_CAPABILITIES[id].id, id);
    assert.ok(SURFACE_CAPABILITIES[id].blocks.length >= 3);
  }
  assert.equal(SURFACE_CAPABILITIES.tray.maxListItems, 5);
  assert.equal(SURFACE_CAPABILITIES.tray.maxControls, 4);
  assert.deepEqual(SURFACE_CAPABILITIES.tray.controlKinds, ["button"]);
  assert.equal(SURFACE_CAPABILITIES.mobile.maxListItems, 50);
  assert.equal(SURFACE_CAPABILITIES.mobile.supportsSafetyLevels, true);
  assert.equal(SURFACE_CAPABILITIES["island-gpui"].blocks.length, 7);
});

test("adaptViewForSurface transparently trims list, controls, actions and stacks for tray", () => {
  const doc = createViewDocument(
    stackBlock({
      direction: "vertical",
      children: [
        listBlock({
          searchBar: { placeholder: "搜索" },
          sections: [
            {
              title: "A",
              items: Array.from({ length: 4 }, (_, i) => ({
                id: `a${i}`,
                title: `Item A${i}`,
                icon: { url: "https://example.com/a.png" },
                detail: { markdown: "hidden detail" },
                actions: [
                  viewAction({ id: "open", title: "Open", shortcut: "mod+o", confirm: { title: "Sure?" }, dispatch: { kind: "command", command: "item.open" } }),
                  viewAction({ id: "copy", title: "Copy", primary: true, dispatch: { kind: "copy", text: "x" } }),
                  viewAction({ id: "cb", title: "Callback", dispatch: { kind: "callback", action: "ping" } }),
                ],
              })),
            },
            {
              title: "B",
              items: Array.from({ length: 4 }, (_, i) => ({ id: `b${i}`, title: `Item B${i}` })),
            },
          ],
        }),
        metricBlock({ value: "99", label: "Sibling dropped" }),
      ],
    }),
    { title: "Bookmarks", staleAfterMs: 60_000 },
  );

  const tray = adaptViewForSurface(doc, "tray");
  assert.equal(tray.downgraded, true);
  assert.equal(tray.view.block.type, "list");
  assert.equal(tray.view.block.items.length, 5);
  assert.equal(tray.view.block.searchBar, undefined);
  assert.equal(tray.view.staleAfterMs, undefined);
  assert.equal(tray.view.block.items[0].actions.length, 1);
  assert.equal(tray.view.block.items[0].actions[0].id, "copy");
  assert.equal(tray.view.block.items[0].icon, undefined);

  const codes = new Set(tray.warnings.map((w) => w.code));
  for (const expected of [
    "stack-flattened",
    "sections-flattened",
    "items-truncated",
    "search-bar-omitted",
    "detail-omitted",
    "rich-icon-omitted",
    "dispatch-unsupported",
    "shortcut-omitted",
    "confirm-omitted",
    "actions-truncated",
    "stale-after-omitted",
  ]) {
    assert.ok(codes.has(expected), `missing warning code ${expected}; got ${[...codes].join(", ")}`);
  }
  assert.equal(validateViewDocument(tray.view).ok, true);
});

test("adaptViewForSurface downgrades unsupported blocks and controls without silent loss", () => {
  const controlsOnlyToggle = createViewDocument(
    controlsBlock({
      items: [
        { kind: "toggle", id: "dnd", label: "勿扰", value: true, action: viewAction({ id: "dnd", title: "勿扰", dispatch: { kind: "command", command: "dnd" } }) },
        { kind: "slider", id: "vol", label: "音量", value: 50, min: 0, max: 100, action: viewAction({ id: "vol", title: "音量", dispatch: { kind: "command", command: "vol" } }) },
      ],
    }),
    { title: "Focus Controls" },
  );

  const trayControls = adaptViewForSurface(controlsOnlyToggle, "tray");
  assert.equal(trayControls.downgraded, true);
  assert.equal(trayControls.view.block.type, "metric");
  assert.ok(trayControls.warnings.some((w) => w.code === "control-kind-unsupported"));
  assert.ok(trayControls.warnings.some((w) => w.code === "block-downgraded"));
  assert.equal(validateViewDocument(trayControls.view).ok, true);

  const formDoc = createViewDocument(
    formBlock({
      fields: [{ id: "q", type: "text", title: "Query" }],
      submitLabel: "提交",
      actions: [viewAction({ id: "open", title: "打开", dispatch: { kind: "command", command: "form.open" } })],
    }),
    { title: "New Issue" },
  );
  for (const surface of ["tray", "mobile", "desktop-card"]) {
    const res = adaptViewForSurface(formDoc, surface);
    assert.equal(res.view.block.type, "metric", `${surface} should downgrade form to metric`);
    assert.ok(res.warnings.some((w) => w.code === "block-downgraded"));
    assert.equal(validateViewDocument(res.view).ok, true);
  }

  const gridDoc = createViewDocument(gridBlock({ items: [{ id: "1", content: { color: "#fff" } }] }), { title: "Palette" });
  const detailDoc = createViewDocument(detailBlock({ markdown: "# Heading\nBody" }), { title: "Readme" });
  assert.equal(adaptViewForSurface(gridDoc, "tray").view.block.type, "metric");
  assert.equal(adaptViewForSurface(detailDoc, "mobile").view.block.type, "metric");
});

test("mobile preserves staleAfterMs and annotates safety levels; island-gpui keeps full stack lossless", () => {
  const doc = createViewDocument(
    controlsBlock({
      items: [
        { kind: "button", id: "lock", label: "锁屏", action: viewAction({ id: "lock", title: "锁屏", destructive: true, dispatch: { kind: "callback", action: "lockScreen" } }) },
        { kind: "toggle", id: "mute", label: "静音", value: false, action: viewAction({ id: "mute", title: "静音", dispatch: { kind: "callback", action: "setMute" } }) },
        { kind: "slider", id: "vol", label: "音量", value: 40, min: 0, max: 100, step: 10, action: viewAction({ id: "vol", title: "音量", dispatch: { kind: "callback", action: "setVolume" } }) },
      ],
    }),
    { title: "System", staleAfterMs: 300_000 },
  );

  const mobile = adaptViewForSurface(doc, "mobile");
  assert.equal(mobile.downgraded, false);
  assert.equal(mobile.view.staleAfterMs, 300_000);
  assert.equal(mobile.view.safetyLevel, "control");
  assert.equal(mobile.view.block.items[0].action.safetyLevel, "control");
  assert.equal(mobile.view.block.items[1].action.safetyLevel, "write");

  const stackDoc = createViewDocument(
    stackBlock({
      direction: "horizontal",
      gap: 12,
      children: [
        metricBlock({ value: "4 / 7", label: "今日待办", progress: { value: 4, max: 7, kind: "ring" } }),
        detailBlock({ markdown: "## Notes" }),
      ],
    }),
    { title: "Dashboard" },
  );
  const gpui = adaptViewForSurface(stackDoc, "island-gpui");
  assert.equal(gpui.downgraded, false);
  assert.equal(gpui.warnings.length, 0);
  assert.equal(gpui.view.block.type, "stack");
  assert.equal(gpui.view.block.children.length, 2);

  const deepDesktop = createViewDocument(
    stackBlock({
      direction: "vertical",
      children: [
        stackBlock({
          direction: "horizontal",
          children: [metricBlock({ value: "1", label: "A" })],
        }),
      ],
    }),
  );
  const desktop = adaptViewForSurface(deepDesktop, "desktop-card");
  assert.equal(desktop.downgraded, true);
  assert.ok(desktop.warnings.some((w) => w.code === "stack-depth-clamped"));
});
