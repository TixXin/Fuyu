import assert from "node:assert/strict";
import { test } from "node:test";
import {
  VIEW_PROTOCOL_VERSION,
  adaptViewForSurface,
  controlsBlock,
  createViewDocument,
  listBlock,
  metricBlock,
  stackBlock,
  validateViewDocument,
  viewAction,
} from "@fuyu/plugin-view";
import { viewCardBody } from "../../../packages/plugin-base/src/app/tray.mjs";
import { checkPatch, checkView } from "../../../packages/plugin-base/src/host/command-view-check.mjs";
import { viewCard } from "../../../plugins/v3/official/mobile-bridge/src/viewCard.ts";
import { normalizeSurfacePayload } from "../../../plugins/v3/official/mobile-bridge/src/mobileService.ts";
import { actionDispatchesOf, asLegacyCommandView, isRichBlockDocument, normalizeQuickPanelDocument } from "../../../src/desktop/ui/features/search/command-view/viewV1.ts";
import { trayCardView } from "../../../src/desktop/ui/windows/tray-menu/pluginCards.ts";
import { readSurfaces } from "../../../src/mobile/src/core/surfaces.ts";
import { resolveViewText as resolveMobileText } from "../../../src/mobile/src/core/viewProtocol.ts";

function sampleMultiSurfaceDocument() {
  return createViewDocument(
    stackBlock({
      direction: "vertical",
      gap: "sm",
      children: [
        metricBlock({
          value: "24°C",
          label: { "zh-CN": "上海", en: "Shanghai" },
          caption: { "zh-CN": "多云 · 体感 25°C", en: "Cloudy · Feels like 25°C" },
          icon: { name: "cloud-sun" },
          tone: "info",
          progress: 0.65,
          actions: [
            viewAction({
              id: "refresh",
              title: { "zh-CN": "刷新", en: "Refresh" },
              primary: true,
              dispatch: { kind: "command", command: "weather.refresh", args: { city: "shanghai" } },
            }),
            viewAction({
              id: "copy-temp",
              title: { "zh-CN": "复制温度", en: "Copy temp" },
              dispatch: { kind: "copy", text: "24°C" },
            }),
            viewAction({
              id: "open-radar",
              title: { "zh-CN": "气象雷达", en: "Radar" },
              dispatch: { kind: "openUrl", url: "https://fuyu.ing/weather" },
            }),
          ],
        }),
        controlsBlock({
          items: [
            {
              kind: "toggle",
              id: "alerts",
              label: { "zh-CN": "降雨提醒", en: "Rain alerts" },
              value: true,
              action: viewAction({
                id: "set-alerts",
                title: "Alerts",
                dispatch: { kind: "callback", action: "setAlerts" },
              }),
            },
            {
              kind: "button",
              id: "share",
              label: { "zh-CN": "发送到…", en: "Send to..." },
              action: viewAction({
                id: "share-intent",
                title: "Send",
                dispatch: { kind: "intent", payloadType: "text/plain", data: { text: "Shanghai 24°C" } },
              }),
            },
          ],
        }),
      ],
    }),
    {
      id: "weather-now",
      title: { "zh-CN": "天气", en: "Weather" },
      staleAfterMs: 300_000,
    },
  );
}

test("one fuyu-view/v1 document converges across tray, quick panel, mobile and island-gpui without silent drops", () => {
  const doc = sampleMultiSurfaceDocument();
  assert.equal(validateViewDocument(doc).ok, true);

  const trayAdapted = viewCardBody(doc, { commands: ["weather.refresh"] }, "zh-CN");
  assert.equal(trayAdapted.protocol, VIEW_PROTOCOL_VERSION);
  assert.equal(trayAdapted.block.type, "metric");
  assert.equal(trayAdapted.block.tone, "info");
  const trayFrontendView = trayCardView(
    {
      plugin: "@fuyu/weather",
      name: "天气",
      card: { kind: "status", title: "天气", value: "24°C", caption: null, tone: "info" },
      view: trayAdapted,
    },
    "zh-CN",
  );
  assert.equal(trayFrontendView.block.type, "metric");
  assert.equal(trayFrontendView.block.actions[0].dispatch.kind, "command");

  const checkedHostView = checkView(doc);
  assert.equal(checkedHostView.protocol, VIEW_PROTOCOL_VERSION);
  const quickDoc = normalizeQuickPanelDocument(checkedHostView, "en");
  assert.equal(isRichBlockDocument(quickDoc), true);
  assert.equal(asLegacyCommandView(quickDoc, "en"), null);
  const dispatches = actionDispatchesOf(quickDoc);
  assert.deepEqual(
    [...dispatches.values()].map((entry) => entry.kind).sort(),
    ["callback", "command", "copy", "intent", "openUrl"],
  );

  const mobileBuilt = viewCard(doc, "zh-CN", 300_000);
  assert.equal(mobileBuilt.view.protocol, VIEW_PROTOCOL_VERSION);
  assert.equal(mobileBuilt.view.block.type, "metric");
  assert.equal(mobileBuilt.card.kind, "status");
  assert.ok(mobileBuilt.warnings.some((warning) => warning.code === "stack-flattened"));
  const phoneSurfaces = readSurfaces({
    surfaces: [
      {
        plugin: "@fuyu/weather",
        surface: "now",
        title: { "zh-CN": "天气", en: "Weather" },
        card: mobileBuilt.card,
        view: mobileBuilt.view,
        methods: [
          { name: "refresh", level: "read" },
          { name: "run", level: "write" },
        ],
        events: [],
        allowed: { read: true, write: true, control: false },
        updatedAt: 10_000,
      },
    ],
  });
  assert.equal(phoneSurfaces.length, 1);
  assert.equal(phoneSurfaces[0].view.protocol, VIEW_PROTOCOL_VERSION);
  assert.equal(phoneSurfaces[0].view.block.type, "metric");
  assert.equal(resolveMobileText(phoneSurfaces[0].view.title, "en"), "Weather");

  const gpuiAdapted = adaptViewForSurface(doc, "island-gpui", { locale: "zh-CN" });
  assert.equal(gpuiAdapted.downgraded, false);
  assert.equal(gpuiAdapted.warnings.length, 0);
  assert.equal(gpuiAdapted.view.block.type, "stack");
  assert.equal(gpuiAdapted.view.block.children.length, 2);

  const desktopCardAdapted = adaptViewForSurface(doc, "desktop-card", { locale: "zh-CN" });
  assert.equal(desktopCardAdapted.view.block.type, "stack");
  assert.ok(desktopCardAdapted.warnings.some((warning) => warning.code === "dispatch-unsupported"));
});

test("legacy views and cards remain backward-compatible across all surfaces", () => {
  const legacyList = {
    type: "list",
    navigationTitle: { "zh-CN": "书签", en: "Bookmarks" },
    sections: [
      {
        id: "main",
        items: [{ id: "1", title: "Fuyu", actions: [{ id: "open", title: "Open", primary: true }] }],
      },
    ],
  };
  assert.equal(checkView(legacyList).type, "list");
  assert.equal(checkPatch(legacyList, { isLoading: true }).view.isLoading, true);
  assert.equal(asLegacyCommandView(legacyList, "en").type, "list");

  const mobileFromLegacy = viewCard(legacyList, "en");
  assert.equal(mobileFromLegacy.card.kind, "list");
  assert.equal(mobileFromLegacy.view.protocol, VIEW_PROTOCOL_VERSION);
  assert.equal(mobileFromLegacy.view.block.type, "list");

  const declared = { id: "list", level: "write", methods: ["open"] };
  const registeredV1 = normalizeSurfacePayload(
    createViewDocument(
      listBlock({
        items: [
          {
            id: "1",
            title: "Doc",
            actions: [viewAction({ id: "open", title: "Open", dispatch: { kind: "callback", action: "open" } })],
          },
        ],
      }),
      { title: "Docs" },
    ),
    declared,
    "en",
  );
  assert.equal(registeredV1.view.protocol, VIEW_PROTOCOL_VERSION);
  assert.equal(registeredV1.card.kind, "list");
  assert.equal(registeredV1.card.items[0].action.method, "open");
});
