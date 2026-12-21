import assert from "node:assert/strict";
import { test } from "node:test";
import {
  MACOS_WIDGET_LIST_LIMITS,
  MACOS_WIDGET_SIZES,
  SURFACE_CAPABILITIES,
  VIEW_LIMITS,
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

test("macos-widget surface profile supports metric, list, controls, stack and button/toggle only", () => {
  assert.ok(VIEW_SURFACES.includes("macos-widget"));
  assert.deepEqual(MACOS_WIDGET_SIZES, ["small", "medium", "large"]);
  assert.deepEqual(MACOS_WIDGET_LIST_LIMITS, {
    small: 3,
    medium: 4,
    large: 10,
    s: 3,
    m: 4,
    l: 10,
  });

  const cap = SURFACE_CAPABILITIES["macos-widget"];
  assert.equal(cap.id, "macos-widget");
  assert.deepEqual(cap.blocks, ["metric", "list", "controls", "stack"]);
  assert.deepEqual(cap.controlKinds, ["button", "toggle"]);
  assert.equal(cap.supportsTimeline, true);
  assert.equal(cap.supportsConfirm, true);
  assert.equal(cap.supportsShortcut, false);
  assert.equal(cap.supportsSearchBar, false);

  const controlsDoc = createViewDocument(
    controlsBlock({
      items: [
        {
          kind: "button",
          id: "refresh",
          label: { "zh-CN": "刷新", en: "Refresh" },
          action: viewAction({
            id: "refresh",
            title: "Refresh",
            shortcut: "mod+r",
            confirm: { title: "Sure?" },
            dispatch: { kind: "command", command: "refresh" },
          }),
        },
        {
          kind: "toggle",
          id: "alerts",
          label: "Alerts",
          value: true,
          action: viewAction({ id: "alerts", title: "Alerts", dispatch: { kind: "command", command: "toggleAlerts" } }),
        },
        {
          kind: "slider",
          id: "days",
          label: "Days",
          value: 5,
          min: 1,
          max: 7,
          action: viewAction({ id: "days", title: "Days", dispatch: { kind: "command", command: "setDays" } }),
        },
      ],
    }),
    { title: "Weather Controls" },
  );

  const adapted = adaptViewForSurface(controlsDoc, "macos-widget");
  assert.equal(adapted.downgraded, true);
  assert.equal(adapted.view.block.type, "controls");
  assert.deepEqual(
    adapted.view.block.items.map((item) => item.kind),
    ["button", "toggle"],
  );
  assert.equal(adapted.view.block.items[0].action.shortcut, undefined);
  assert.deepEqual(adapted.view.block.items[0].action.confirm, { title: "Sure?" });
  assert.ok(adapted.warnings.some((item) => item.code === "control-kind-unsupported"));
  assert.ok(adapted.warnings.some((item) => item.code === "shortcut-omitted"));
  assert.ok(!adapted.warnings.some((item) => item.code === "confirm-omitted"));
  assert.equal(validateViewDocument(adapted.view).ok, true);

  for (const unsupported of [
    gridBlock({ items: [{ id: "g1", content: { emoji: "☀️" } }] }),
    detailBlock({ markdown: "# Forecast\nClear sky" }),
    formBlock({ fields: [{ id: "city", type: "text", title: "City" }] }),
  ]) {
    const downgraded = adaptViewForSurface(createViewDocument(unsupported, { title: "Weather" }), "macos-widget");
    assert.equal(downgraded.view.block.type, "metric");
    assert.ok(downgraded.warnings.some((item) => item.code === "block-downgraded"));
    assert.equal(validateViewDocument(downgraded.view).ok, true);
  }
});

test("macos-widget enforces 3 / 4 / 10 list item caps for small, medium and large widget sizes", () => {
  const flatDoc = createViewDocument(
    listBlock({
      searchBar: { placeholder: "Search cities" },
      items: Array.from({ length: 12 }, (_, index) => ({
        id: `city-${index}`,
        title: `City ${index}`,
        subtitle: `${18 + index}°`,
      })),
    }),
    { title: "Saved Cities" },
  );

  const small = adaptViewForSurface(flatDoc, "macos-widget", { size: "small" });
  const medium = adaptViewForSurface(flatDoc, "macos-widget", { size: "medium" });
  const large = adaptViewForSurface(flatDoc, "macos-widget", { size: "large" });
  const defaultLarge = adaptViewForSurface(flatDoc, "macos-widget");

  assert.equal(small.view.block.items.length, 3);
  assert.equal(medium.view.block.items.length, 4);
  assert.equal(large.view.block.items.length, 10);
  assert.equal(defaultLarge.view.block.items.length, 10);
  assert.equal(small.view.block.searchBar, undefined);
  assert.ok(small.warnings.some((item) => item.code === "items-truncated"));

  const sectionedDoc = createViewDocument(
    listBlock({
      sections: [
        { id: "pinned", title: "Pinned", items: Array.from({ length: 3 }, (_, i) => ({ id: `p-${i}`, title: `Pinned ${i}` })) },
        { id: "recent", title: "Recent", items: Array.from({ length: 5 }, (_, i) => ({ id: `r-${i}`, title: `Recent ${i}` })) },
      ],
    }),
  );
  const mediumSectioned = adaptViewForSurface(sectionedDoc, "macos-widget", { size: "medium" });
  const totalMediumItems = mediumSectioned.view.block.sections.reduce((sum, sec) => sum + sec.items.length, 0);
  assert.equal(totalMediumItems, 4);

  assert.throws(() => adaptViewForSurface(flatDoc, "macos-widget", { size: "giant" }), /unknown macos-widget size/);
});

test("validateViewDocument and adaptViewForSurface handle optional timeline entries across surfaces", () => {
  const validTimelineDoc = createViewDocument(
    metricBlock({ value: "22°", label: "Beijing", caption: "Clear" }),
    {
      id: "weather-now",
      title: "Weather",
      timeline: [
        {
          at: "2026-12-20T20:00:00.000Z",
          title: "20:00",
          block: stackBlock({
            direction: "vertical",
            children: [
              metricBlock({ value: "20°", label: "Beijing", caption: "Partly cloudy" }),
              listBlock({ items: Array.from({ length: 6 }, (_, i) => ({ id: `h-${i}`, title: `Hour ${i}` })) }),
            ],
          }),
        },
        {
          at: 1_797_800_400_000,
          block: detailBlock({ markdown: "# Late night\nCool breeze" }),
        },
      ],
    },
  );

  const checkOk = validateViewDocument(validTimelineDoc);
  assert.equal(checkOk.ok, true, JSON.stringify(checkOk.errors));

  const adaptedSmall = adaptViewForSurface(validTimelineDoc, "macos-widget", { size: "small" });
  assert.equal(adaptedSmall.view.timeline.length, 2);
  assert.equal(adaptedSmall.view.timeline[0].block.children[1].items.length, 3);
  assert.equal(adaptedSmall.view.timeline[1].block.type, "metric");
  assert.equal(validateViewDocument(adaptedSmall.view).ok, true);

  const adaptedTray = adaptViewForSurface(validTimelineDoc, "tray");
  assert.equal(adaptedTray.view.timeline, undefined);
  assert.ok(adaptedTray.warnings.some((item) => item.code === "timeline-omitted"));

  const badTimestamp = createViewDocument(metricBlock({ value: "22°", label: "Beijing" }), {
    timeline: [{ at: "not-a-date", block: metricBlock({ value: "21°", label: "Beijing" }) }],
  });
  const badTsResult = validateViewDocument(badTimestamp);
  assert.equal(badTsResult.ok, false);
  assert.ok(badTsResult.errors.some((err) => err.path === "timeline[0].at" && err.code === "invalid-timestamp"));

  const tooManyFrames = createViewDocument(metricBlock({ value: "22°", label: "Beijing" }), {
    timeline: Array.from({ length: VIEW_LIMITS.timelineEntries + 1 }, (_, i) => ({
      at: 1_797_800_000_000 + (i + 1) * 3_600_000,
      block: metricBlock({ value: `${20 - (i % 5)}°`, label: "Beijing" }),
    })),
  });
  const tooManyResult = validateViewDocument(tooManyFrames);
  assert.equal(tooManyResult.ok, false);
  assert.ok(tooManyResult.errors.some((err) => err.path === "timeline" && err.code === "too-many"));
});
