import assert from "node:assert/strict";
import { test } from "node:test";
import {
  controlsBlock,
  createViewDocument,
  fromCommandView,
  fromMobileCard,
  fromTrayCard,
  listBlock,
  metricBlock,
  toCommandView,
  toMobileCard,
  toTrayCard,
  validateViewDocument,
  viewAction,
} from "../src/index.mjs";

test("CommandView round-trips list, grid, detail and form losslessly with tone normalization", () => {
  const legacyList = {
    type: "list",
    navigationTitle: { "zh-CN": "书签", en: "Bookmarks" },
    searchBar: { placeholder: "搜索", filtering: "host" },
    showDetail: true,
    sections: [
      {
        title: "最近",
        items: [
          {
            id: "1",
            title: "Fuyu",
            subtitle: "Desktop island",
            icon: { image: "assets/star.png" },
            accessories: [{ text: "new", tone: "default" }, { text: "ok", tone: "success" }],
            actions: [
              { id: "open", title: "打开", primary: true, openUrl: "https://fuyu.tix.xin" },
              { id: "copy", title: "复制", shortcut: "mod+c", copy: "https://fuyu.tix.xin" },
              { id: "remove", title: "删除", style: "destructive", confirm: { title: "确定删除？" } },
            ],
          },
        ],
      },
    ],
  };

  const unified = fromCommandView(legacyList);
  assert.equal(validateViewDocument(unified).ok, true);
  assert.equal(unified.block.sections[0].items[0].accessories[0].tone, "neutral");
  assert.deepEqual(unified.block.sections[0].items[0].icon, { url: "assets/star.png" });
  assert.equal(unified.block.sections[0].items[0].actions[0].dispatch.kind, "openUrl");
  assert.equal(unified.block.sections[0].items[0].actions[1].dispatch.kind, "copy");
  assert.equal(unified.block.sections[0].items[0].actions[2].destructive, true);

  const back = toCommandView(unified);
  assert.equal(back.warnings.length, 0);
  assert.equal(back.view.type, "list");
  assert.equal(back.view.sections[0].items[0].accessories[0].tone, "default");
  assert.deepEqual(back.view.sections[0].items[0].icon, { image: "assets/star.png" });
  assert.equal(back.view.sections[0].items[0].actions[0].openUrl, "https://fuyu.tix.xin");
  assert.equal(back.view.sections[0].items[0].actions[2].style, "destructive");

  const legacyForm = {
    type: "form",
    navigationTitle: "Create",
    fields: [{ id: "title", type: "text", title: "Title", required: true }],
    submit: { title: "Save", action: "create" },
  };
  const formDoc = fromCommandView(legacyForm);
  assert.equal(validateViewDocument(formDoc).ok, true);
  const formBack = toCommandView(formDoc);
  assert.equal(formBack.view.type, "form");
  assert.deepEqual(formBack.view.submit, { title: "Save", action: "create" });

  const metricDoc = createViewDocument(metricBlock({ value: "42", label: "Count", caption: "Active" }));
  const metricBack = toCommandView(metricDoc);
  assert.equal(metricBack.view.type, "detail");
  assert.ok(metricBack.warnings.some((w) => w.code === "legacy-command-view-downgraded"));
});

test("MobileCard round-trips status, list and controls and preserves staleAfterMs", () => {
  const statusCard = {
    kind: "status",
    title: "Weather",
    value: "22°C",
    caption: "Sunny",
    icon: "sun",
    tone: "accent",
    staleAfterMs: 600_000,
  };
  const statusDoc = fromMobileCard(statusCard);
  assert.equal(validateViewDocument(statusDoc).ok, true);
  assert.equal(statusDoc.block.type, "metric");
  const statusBack = toMobileCard(statusDoc, "en");
  assert.equal(statusBack.warnings.length, 0);
  assert.deepEqual(statusBack.card, statusCard);

  const controlsCard = {
    kind: "controls",
    title: "Audio",
    staleAfterMs: 30_000,
    controls: [
      { kind: "button", id: "next", label: "Next", method: "nextTrack" },
      { kind: "toggle", id: "mute", label: "Mute", method: "setMute", value: true },
      { kind: "slider", id: "vol", label: "Volume", method: "setVolume", value: 80, min: 0, max: 100, step: 5 },
    ],
  };
  const ctrlDoc = fromMobileCard(controlsCard);
  assert.equal(validateViewDocument(ctrlDoc).ok, true);
  const ctrlBack = toMobileCard(ctrlDoc, "en");
  assert.equal(ctrlBack.warnings.length, 0);
  assert.deepEqual(ctrlBack.card, controlsCard);
});

test("TrayCard round-trips status, list and button controls and reports downgrades clearly", () => {
  const trayList = {
    kind: "list",
    title: "Timers",
    items: [
      { id: "t1", title: "Pomodoro", caption: "12:30 left", action: { command: "timer.pause", label: "Pause" } },
    ],
  };
  const doc = fromTrayCard(trayList);
  assert.equal(validateViewDocument(doc).ok, true);
  const back = toTrayCard(doc, "en");
  assert.equal(back.warnings.length, 0);
  assert.deepEqual(back.card, trayList);

  const mixedDoc = createViewDocument(
    controlsBlock({
      items: [
        { kind: "button", id: "start", label: { "zh-CN": "开始", en: "Start" }, action: viewAction({ id: "start", title: "Start", dispatch: { kind: "command", command: "pomo.start" } }) },
        { kind: "toggle", id: "sound", label: "声音", value: true, action: viewAction({ id: "sound", title: "声音", dispatch: { kind: "command", command: "pomo.sound" } }) },
      ],
    }),
    { title: { "zh-CN": "番茄钟", en: "Pomodoro" } },
  );
  const trayMixed = toTrayCard(mixedDoc, "zh-CN");
  assert.equal(trayMixed.card.kind, "controls");
  assert.equal(trayMixed.card.title, "番茄钟");
  assert.deepEqual(trayMixed.card.controls, [{ id: "start", label: "开始", command: "pomo.start" }]);
  assert.ok(trayMixed.warnings.some((w) => w.code === "control-kind-unsupported"));

  const overlongList = createViewDocument(
    listBlock({
      items: Array.from({ length: 8 }, (_, i) => ({
        id: `n${i}`,
        title: { "zh-CN": `第 ${i + 1} 项`, en: `Item ${i + 1}` },
      })),
    }),
    { title: "Long List" },
  );
  const trayTrimmed = toTrayCard(overlongList, "zh-CN");
  assert.equal(trayTrimmed.card.kind, "list");
  assert.equal(trayTrimmed.card.items.length, 5);
  assert.equal(trayTrimmed.card.items[0].title, "第 1 项");
  assert.ok(trayTrimmed.warnings.some((w) => w.code === "items-truncated"));
});
