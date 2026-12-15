import { act, createElement, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import type { PluginHostView, PluginStatus } from "../../../src/desktop/ui/windows/settings/usePluginHostStatus";
import { PluginsView } from "../../../src/desktop/ui/windows/settings/PluginsSettingsPage";
import { HOST, ipc, market } from "./pluginPageMocks";

export async function checkDependents({ check, click, press, settle }: {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  press: (element: Element, key: string) => Promise<void>;
  settle: (ms?: number) => Promise<void>;
}) {
  const base: PluginStatus = {
    id: "@fuyu/focus-base",
    name: "@fuyu/focus-base",
    displayName: { "zh-CN": "专注基座", en: "Focus Base" },
    state: "running",
    kind: "third-party",
    source: "market",
  };
  const hard: PluginStatus = {
    id: "@fuyu/focus-hard",
    name: "@fuyu/focus-hard",
    displayName: { "zh-CN": "硬依赖插件", en: "Hard Dependent" },
    state: "running",
    kind: "third-party",
    source: "market",
    requires: { "@fuyu/focus-base": "^1.0.0" },
  };
  const soft: PluginStatus = {
    id: "@fuyu/focus-soft",
    name: "@fuyu/focus-soft",
    displayName: { "zh-CN": "软依赖插件", en: "Soft Enhancer" },
    state: "running",
    kind: "third-party",
    source: "market",
    enhances: [{ id: "@fuyu/focus-base", range: "^1.0.0", found: "1.0.0", off: false, active: true }],
  };
  const view: PluginHostView = { connection: "open", plugins: [base, hard, soft], host: HOST, memory: null, safeMode: null };
  const host = document.createElement("section");
  host.className = "gallery__stage settings-stage";
  host.dataset.stage = "dependents-temp";
  document.body.append(host);
  const root = createRoot(host);
  const beforeCalls = market.calls.length;
  try {
    await act(async () => {
      root.render(createElement(StrictMode, null, createElement(I18nProvider, null, createElement(PluginsView, { view, builtins: ipc.builtins }))));
    });
    await settle(80);
    const baseRow = host.querySelector<HTMLElement>(".plugin-row[data-plugin='@fuyu/focus-base']");
    await click(baseRow?.querySelector(".plugin-row__switch input"));
    await settle(60);
    const disableModal = document.querySelector<HTMLElement>("[data-disable-confirm='@fuyu/focus-base']");
    check(
      Boolean(disableModal)
        && Boolean(disableModal?.querySelector("[data-dependents-required] [data-dependent-id='@fuyu/focus-hard']"))
        && Boolean(disableModal?.querySelector("[data-dependents-enhanced] [data-dependent-id='@fuyu/focus-soft']")),
      "Disabling a foundation plugin opens a confirmation listing both hard requires and soft enhances dependents",
    );
    await click(disableModal?.querySelector("[data-action='confirm-disable-plugin']"));
    await settle(80);
    const disableCalls = market.calls.slice(beforeCalls);
    check(
      disableCalls.includes("enabled:@fuyu/focus-base=false") && disableCalls.includes("enabled:@fuyu/focus-hard=false") && !disableCalls.includes("enabled:@fuyu/focus-soft=false"),
      "Confirming turns off the foundation and its hard dependents while leaving soft enhancers on",
    );

    await click(baseRow?.querySelector(".plugin-row__name"));
    await settle(60);
    const detail = document.querySelector<HTMLElement>("[data-plugin-detail='@fuyu/focus-base']");
    await click(detail?.querySelector("[data-action='uninstall-plugin']"));
    await settle(60);
    const uninstallBox = detail?.querySelector<HTMLElement>("[data-uninstall-confirm]");
    check(
      Boolean(uninstallBox?.querySelector("[data-dependents-list='uninstall'] [data-dependents-required] [data-dependent-id='@fuyu/focus-hard']"))
        && Boolean(uninstallBox?.querySelector("[data-dependents-list='uninstall'] [data-dependents-enhanced] [data-dependent-id='@fuyu/focus-soft']")),
      "Uninstalling a foundation plugin lists hard and soft dependents in the confirmation panel",
    );
    if (detail) await press(detail, "Escape");
    await settle(40);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    market.calls.length = beforeCalls;
  }
}
