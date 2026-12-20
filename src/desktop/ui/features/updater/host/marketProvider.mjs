import { actionsV1 } from "../../../../../../packages/plugin-services/src/services/actions.mjs";
import { marketV1 } from "../../../../../../packages/plugin-services/src/services/market.mjs";
import { createMarketService } from "./market.mjs";
import { marketError } from "./marketStore.mjs";

export const SETTINGS_WINDOW = "settings";
export const ONBOARDING_WINDOW = "onboarding";
export const OFFLINE_IMPORT_WINDOWS = Object.freeze([SETTINGS_WINDOW, ONBOARDING_WINDOW]);
export const TRUSTED_MARKET_WINDOWS = OFFLINE_IMPORT_WINDOWS;
export const SETTINGS_ONLY_METHODS = Object.freeze(["installFile", "installBundle", "setEnabled", "uninstall", "dismissAutoUpdated", "setBeta", "errorReports", "setErrorReports", "exportErrorReports", "clearErrorReports", "installAction", "uninstallAction", "tryPackage", "inspectSource", "addSource", "removeSource", "refreshSource"]);
export const OFFLINE_IMPORT_METHODS = Object.freeze(["inspectPackages", "installFiles"]);
export const ONBOARDING_MARKET_METHODS = Object.freeze(["refresh", "installMarket", "setManualAllowed", ...OFFLINE_IMPORT_METHODS]);

function describeCaller(caller) {
  return typeof caller?.plugin === "string"
    ? `plugin ${caller.plugin}`
    : typeof caller?.window === "string"
      ? `window "${caller.window}"`
      : "an unknown caller";
}

export function assertSettingsWindow(method, caller) {
  if (caller?.window === SETTINGS_WINDOW && caller.plugin === undefined) return;
  throw marketError("forbidden", `market/v1 ${method} only answers the settings window, not ${describeCaller(caller)}`);
}

export function assertOfflineImportWindow(method, caller) {
  if (OFFLINE_IMPORT_WINDOWS.includes(caller?.window) && caller.plugin === undefined) return;
  throw marketError("forbidden", `market/v1 ${method} only answers the settings or onboarding window, not ${describeCaller(caller)}`);
}

export function provideMarketService(ctx, options = {}) {
  const reloadConfig = async (info) => {
    if (!ctx?.loader || typeof ctx.loader.entries !== "function") return;
    if (typeof info?.removedId === "string" && info.removedId) {
      const target = [...ctx.loader.entries()].find((entry) => entry?.options?.id === info.removedId);
      if (target && typeof target.dispose === "function") await target.dispose();
    }
    for (const entry of ctx.loader.entries()) {
      const subtree = entry?.subtree;
      if (typeof subtree?.reapply === "function") await subtree.reapply();
      else if (typeof subtree?.refresh === "function") await subtree.refresh();
    }
  };
  const forgetSecrets = typeof ctx?.rust?.call === "function" ? (id) => ctx.rust.call("pluginKernel.secretClear", { plugin: id }) : null;
  const forgetApprovalGrant = typeof ctx?.rust?.call === "function" ? (id) => ctx.rust.call("approvals.clearGrant", { pluginId: id }) : null;
  const forgetSystemGrant = typeof ctx?.rust?.call === "function"
    ? (id) => Promise.allSettled([
      ctx.rust.call("systemControl.clearGrant", { pluginId: id }),
      ctx.rust.call("pointerMonitor.clearGrant", { pluginId: id }),
      ctx.rust.call("selection.clearGrant", { pluginId: id }),
      ctx.rust.call("desktopWidgets.clearGrant", { pluginId: id }),
      ctx.rust.call("notifications.clearPlugin", { pluginId: id }),
      ctx.rust.call("pluginLink.clearApproval", { pluginId: id }),
    ])
    : null;
  const actions = typeof ctx?.services?.get === "function" ? ctx.services.get(actionsV1) : null;
  let provider = null;
  const service = createMarketService({ dataDir: ctx.dataDir, onConfigChanged: reloadConfig, forgetSecrets, forgetApprovalGrant, forgetSystemGrant, actions, onInstallProgress: (payload) => provider?.emit("installProgress", payload), ...options });
  provider = ctx.services.provide(marketV1, {
    catalog: () => service.catalog(),
    details: (params) => service.details(params),
    media: (params) => service.media(params),
    inspectPackage: (params) => service.inspectPackage(params),
    actionDetails: (params) => service.actionDetails(params),
    ...Object.fromEntries(SETTINGS_ONLY_METHODS.map((method) => [method, (params, caller) => {
      assertSettingsWindow(method, caller);
      return service[method](params);
    }])),
    ...Object.fromEntries(ONBOARDING_MARKET_METHODS.map((method) => [method, (params, caller) => {
      assertOfflineImportWindow(method, caller);
      return service[method](params);
    }])),
  });
  const off = service.subscribe((payload) => provider.emit("changed", payload));
  if (typeof ctx.on === "function" && typeof ctx.effect === "function") ctx.effect(() => ctx.on("plugin-base/fault", (plugin, error) => service.recordFault(plugin, error)), "market.v1.errorReports");
  if (typeof ctx.effect === "function") ctx.effect(() => off, "market.v1.changed");
  return service;
}
