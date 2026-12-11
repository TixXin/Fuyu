import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { compareVersions, selectVersions } from "../../../../../../packages/plugin-market/src/index.mjs";
import { DATA_DIR, dataDirOf } from "../../../../../../packages/plugin-base/src/host/data.mjs";
import { applyRevocationsToDir, removeInstalledFromYml, uninstallPackage, writeInstalledToYml } from "../../../../../../packages/plugin-cli/src/installer.mjs";
import { actionsV1 } from "../../../../../../packages/plugin-services/src/services/actions.mjs";
import { marketV1 } from "../../../../../../packages/plugin-services/src/services/market.mjs";
import { createMarketActions } from "./marketActions.mjs";
import { createBetaMethods } from "./marketBetaMethods.mjs";
import { createErrorReportMethods } from "./marketErrorReports.mjs";
import { betaOf } from "./marketBeta.mjs";
import { dismissAutoUpdated, mergeAutoUpdated } from "./marketAutoUpdated.mjs";
import { getMarketPluginDetails } from "./marketDetails.mjs";
import { createBundleInstaller } from "./marketBundles.mjs";
import { fetchVerifiedIndex } from "./marketIndex.mjs";
import { createMarketInstaller } from "./marketInstall.mjs";
import { createMarketMedia } from "./marketMedia.mjs";
import { createManualPackageHandler } from "./marketPackageSignature.mjs";
import { createMarketTry } from "./marketTry.mjs";
import { readSignedCachedIndex, reconcileOfficialMarketFlags } from "./marketOfficialMigration.mjs";
import { refreshRevocations } from "./marketRevocations.mjs";
import { createMarketDownloader, MIRRORS_FILE_NAME } from "./marketSources.mjs";
import {
  INDEX_FILE, INDEX_SIG_FILE, buildMarketSnapshot, confirmationFromManifest, detectTrustChange, isObject,
  marketError, parseAppVersionFromArgv, planRequiredDependencies, readInstalledPackages, readState, readYmlEntries, readVerifiedCachedIndex,
  resolvePinnedAuthor, revocationView, toTimestamp, writeState,
} from "./marketStore.mjs";

export { parseAppVersionFromArgv };

export const DEFAULT_TRUST = Object.freeze({
  index: Object.freeze([Object.freeze({ keyId: "d5a27e09caa2594b", publicKey: "eDA1G3SVRyRrRYn6MrI7D3MPSANyngEApnk0U1v9tfE=" })]),
  revocation: Object.freeze([Object.freeze({ keyId: "63fd60abfbf525be", publicKey: "GlFZU5NMzeKCWMUrp9euiH/Eemc0H6W2wDqolVd99ig=" })]),
});

export const DEFAULT_INDEX_URL = "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/index.v3.json";
export const DEFAULT_REVOKED_URL = "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/revoked.v3.json";

export function createMarketService(options = {}) {
  const dataDir = options.dataDir;
  if (typeof dataDir !== "string" || !dataDir) throw new TypeError("createMarketService requires options.dataDir");
  const pluginsDir = options.pluginsDir ?? dirname(dirname(dataDir));
  const appVersion = options.appVersion ?? parseAppVersionFromArgv();
  const platform = options.platform ?? (process.platform === "darwin" ? "macos" : "windows");
  const trust = options.trust ?? DEFAULT_TRUST;
  const fetchImpl = options.fetchImpl ?? globalThis.fetch;
  const indexUrl = options.indexUrl ?? DEFAULT_INDEX_URL;
  const revokedUrl = options.revokedUrl ?? DEFAULT_REVOKED_URL;
  const nowFn = typeof options.now === "function" ? options.now : () => options.now ?? Date.now();
  const onConfigChanged = typeof options.onConfigChanged === "function" ? options.onConfigChanged : null;
  const forgetSecrets = typeof options.forgetSecrets === "function" ? options.forgetSecrets : null;
  const forgetApprovalGrant = typeof options.forgetApprovalGrant === "function" ? options.forgetApprovalGrant : null;
  const forgetSystemGrant = typeof options.forgetSystemGrant === "function" ? options.forgetSystemGrant : null;
  const listeners = new Set();

  const notifyProgress = typeof options.onInstallProgress === "function" ? options.onInstallProgress : () => undefined;
  const notifyChanged = () => {
    for (const fn of [...listeners]) fn({});
  };
  const mirrorsFile = options.mirrorsFile ?? join(dirname(pluginsDir), MIRRORS_FILE_NAME);
  const downloader = createMarketDownloader({ fetchImpl, now: () => toTimestamp(nowFn()), mirrorsFile, policy: options.mirrorPolicy ?? null });
  const snapshot = () => buildMarketSnapshot({ dataDir, pluginsDir, appVersion, platform, trust, now: nowFn(), lastSource: downloader.last() });
  const media = createMarketMedia({ dataDir, downloader, readDoc: () => readVerifiedCachedIndex(dataDir, trust, nowFn()).doc });
  const tryPackages = createMarketTry({ dataDir, downloader, context: () => ({ doc: readVerifiedCachedIndex(dataDir, trust, nowFn()).doc, appVersion, platform, now: nowFn(), revocations: readState(dataDir).revocations }) });
  const marketActions = createMarketActions({
    dataDir, downloader, appVersion, platform, actions: options.actions ?? null, notify: () => notifyChanged(),
    context: () => ({ doc: readVerifiedCachedIndex(dataDir, trust, nowFn()).doc, now: nowFn(), revocations: readState(dataDir).revocations }),
  });
  const withActions = marketActions.withCatalog;

  const errorReports = createErrorReportMethods({ dataDir, pluginsDir, appVersion, platform, fetchImpl, now: () => toTimestamp(nowFn()) });
  const { verifyMarketStep, downloadAndInstallSteps, runSilentAutoUpdates } = createMarketInstaller({ pluginsDir, appVersion, platform, downloader });

  const announceInstalled = async () => {
    if (onConfigChanged) await onConfigChanged();
    notifyChanged();
  };
  const manualHandler = createManualPackageHandler({ dataDir, pluginsDir, appVersion, trust, nowFn, announceInstalled });

  const installOne = async (params, { announce = true } = {}) => {
    if (!isObject(params) || typeof params.name !== "string" || !params.name) {
      throw marketError("bad-params", "installMarket expects { name, version? }");
    }
    const state = readState(dataDir);
    const now = nowFn();
    const { doc, error } = readVerifiedCachedIndex(dataDir, trust, now);
    if (!doc) throw marketError(error ?? "no-index", "Market index is not available; refresh first");
    const pluginEntry = doc.plugins.find((item) => item.name === params.name);
    if (!pluginEntry) throw marketError("not-found", `Plugin ${params.name} is not in the market index`);
    let versionEntry = null;
    if (typeof params.version === "string" && params.version) {
      versionEntry = pluginEntry.versions.find((item) => item.version === params.version) ?? null;
    } else {
      const selected = selectVersions(pluginEntry, { fuyuVersion: appVersion, platform, now, revocations: state.revocations, prerelease: betaOf(state, pluginEntry.name) });
      versionEntry = selected.install?.entry ?? selected.manual?.entry ?? null;
    }
    if (!versionEntry) throw marketError("not-found", `No matching version found for ${params.name}`);

    const installedById = new Map(readInstalledPackages(pluginsDir).map((item) => [item.id, item]));
    const currentInst = installedById.get(pluginEntry.name) ?? null;
    const currentPin = currentInst ? resolvePinnedAuthor(pluginEntry, currentInst.version, state.trustedAuthors) : null;
    const isUpgrade = Boolean(currentInst) && compareVersions(versionEntry.version, currentInst.version) > 0;
    const trustChange = isUpgrade ? detectTrustChange(pluginEntry, versionEntry, currentPin) : null;

    const depPlan = planRequiredDependencies({ doc, rootName: pluginEntry.name, rootEntry: versionEntry, installedById, appVersion, platform, now, revocations: state.revocations, strict: true });
    const steps = [...depPlan.map((dep) => verifyMarketStep(dep.plugin, dep.entry)), verifyMarketStep(pluginEntry, versionEntry)];
    const onProgress = (progress) => notifyProgress({ name: pluginEntry.name, ...progress });
    const { lastInstalled, trustedAuthors } = await downloadAndInstallSteps(steps, state.revocations, state.trustedAuthors, null, { onProgress, starting: announce });
    const nextRevokedDisabled = { ...state.revokedDisabled };
    const nextManualSignatures = { ...state.manualSignatures };
    for (const step of steps) {
      delete nextRevokedDisabled[step.pluginEntry.name];
      delete nextManualSignatures[step.pluginEntry.name];
    }
    writeState(dataDir, { ...state, trustedAuthors, manualSignatures: nextManualSignatures, revokedDisabled: nextRevokedDisabled });
    if (announce) await announceInstalled();
    return {
      id: lastInstalled.id,
      version: lastInstalled.version,
      source: "market",
      sha256: lastInstalled.sha256,
      confirmation: confirmationFromManifest(versionEntry.manifest, { unreviewed: false, official: pluginEntry.publisher?.official === true, trustChange, requiredPlugins: depPlan.map((dep) => dep.name) }),
    };
  };

  const installBundle = createBundleInstaller({
    snapshot,
    installOne,
    installedIds: () => new Set(readInstalledPackages(pluginsDir).map((item) => item.id)),
    afterInstall: announceInstalled,
    fail: marketError,
  });

  return {
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },

    catalog: async () => withActions(snapshot()),

    ...marketActions.methods,

    ...createBetaMethods({ dataDir, notify: notifyChanged }),

    ...errorReports.methods,

    recordFault: errorReports.recordFault,

    details: (params) => getMarketPluginDetails(params, { dataDir, pluginsDir, appVersion, platform, trust, downloader, now: nowFn() }),

    media: (params) => media.get(params),
    tryPackage: (params) => tryPackages.get(params),

    autoUpdate: async () => {
      const state = readState(dataDir);
      const now = nowFn();
      const { doc } = readVerifiedCachedIndex(dataDir, trust, now);
      if (!doc) return withActions(snapshot());
      const actionUpgrades = await marketActions.sync(doc, { now, revocations: state.revocations, update: true });
      const { upgraded: pluginUpgrades, trustedAuthors, revokedDisabled } = await runSilentAutoUpdates({
        doc,
        revocations: state.revocations,
        trustedAuthors: state.trustedAuthors,
        revokedDisabled: state.revokedDisabled,
        beta: state.beta,
        now,
      });
      const upgraded = [...pluginUpgrades, ...actionUpgrades];
      if (upgraded.length > 0) {
        writeState(dataDir, { ...state, trustedAuthors, revokedDisabled, autoUpdated: mergeAutoUpdated(readState(dataDir).autoUpdated, upgraded, toTimestamp(now)) });
        if (onConfigChanged && pluginUpgrades.length > 0) await onConfigChanged();
        notifyChanged();
      }
      return withActions(snapshot());
    },

    reconcileOfficial: async () => {
      const state = readState(dataDir);
      const doc = readSignedCachedIndex(dataDir, trust, nowFn());
      const migrated = reconcileOfficialMarketFlags({ pluginsDir, doc, trustedAuthors: state.trustedAuthors });
      if (migrated.length > 0) {
        await Promise.resolve();
        if (onConfigChanged) await onConfigChanged();
        notifyChanged();
      }
      return migrated;
    },

    refresh: async (params = {}) => {
      const shouldAutoUpdate = !isObject(params) || params.autoUpdate !== false;
      const state = readState(dataDir);
      const now = nowFn();
      const fetched = await fetchVerifiedIndex({ downloader, indexUrl, trust, lastSerial: state.lastIndexSerial ?? undefined, now });
      const opened = { doc: fetched.doc };
      const indexText = fetched.text;
      const indexSig = fetched.signature;

      const revoked = await refreshRevocations({ downloader, revokedUrl, trust, saved: state.revocations, now, index: opened.doc });
      const nextRevocations = revoked.revocations;

      mkdirSync(dataDir, { recursive: true });
      writeFileSync(join(dataDir, INDEX_FILE), indexText, "utf8");
      writeFileSync(join(dataDir, INDEX_SIG_FILE), `${JSON.stringify(indexSig, null, 2)}\n`, "utf8");
      const migratedOfficial = reconcileOfficialMarketFlags({ pluginsDir, doc: opened.doc, trustedAuthors: state.trustedAuthors });

      let nextRevokedDisabled = { ...state.revokedDisabled };
      let disabledCount = 0;
      if (revoked.updated) {
        const beforeRevoke = readInstalledPackages(pluginsDir);
        const beforeById = new Map(beforeRevoke.map((item) => [item.id, item]));
        const disabledIds = applyRevocationsToDir(pluginsDir, nextRevocations, { installed: beforeRevoke }).disabled;
        disabledCount = disabledIds.length;
        const stamp = toTimestamp(now);
        for (const id of disabledIds) {
          const prev = beforeById.get(id);
          if (!prev) continue;
          const existing = nextRevokedDisabled[id];
          if (!existing || existing.version !== prev.version) {
            nextRevokedDisabled[id] = { wasEnabled: prev.enabled, version: prev.version, at: stamp };
          }
        }
      }

      let nextTrustedAuthors = state.trustedAuthors;
      let upgraded = [];
      if (shouldAutoUpdate) {
        const autoRes = await runSilentAutoUpdates({
          doc: opened.doc,
          revocations: nextRevocations,
          trustedAuthors: nextTrustedAuthors,
          revokedDisabled: nextRevokedDisabled,
          beta: state.beta,
          now,
        });
        upgraded = autoRes.upgraded;
        nextTrustedAuthors = autoRes.trustedAuthors;
        nextRevokedDisabled = autoRes.revokedDisabled;
      }
      const actionUpgrades = await marketActions.sync(opened.doc, { now, revocations: nextRevocations, update: shouldAutoUpdate });

      writeState(dataDir, {
        ...state,
        lastIndexSerial: opened.doc.serial,
        revocations: nextRevocations,
        trustedAuthors: nextTrustedAuthors,
        revokedDisabled: nextRevokedDisabled,
        updatedAt: toTimestamp(now),
        lastError: null,
        revocationWarning: revoked.warning,
        lastSource: downloader.last() ?? state.lastSource,
        autoUpdated: mergeAutoUpdated(readState(dataDir).autoUpdated, [...upgraded, ...actionUpgrades], toTimestamp(now)),
      });
      if ((disabledCount > 0 || upgraded.length > 0 || migratedOfficial.length > 0) && onConfigChanged) await onConfigChanged();
      notifyChanged();
      const next = snapshot();
      void media.refreshed(opened.doc, next.plugins);
      return withActions(next);
    },

    inspectPackage: (params) => manualHandler.inspectPackage(params),

    installMarket: (params) => installOne(params),

    installBundle,

    installFile: (params) => manualHandler.installFile(params),

    dismissAutoUpdated: async (params) => {
      if (!isObject(params) || typeof params.at !== "number") throw marketError("bad-params", "dismissAutoUpdated expects { at: number }");
      const state = readState(dataDir);
      writeState(dataDir, { ...state, autoUpdated: dismissAutoUpdated(state.autoUpdated, params.at) });
      notifyChanged();
      return { dismissed: true };
    },

    setManualAllowed: async (params) => {
      if (!isObject(params) || typeof params.allowed !== "boolean") {
        throw marketError("bad-params", "setManualAllowed expects { allowed: boolean }");
      }
      const state = readState(dataDir);
      writeState(dataDir, { ...state, manualAllowed: params.allowed });
      notifyChanged();
      return { manualAllowed: params.allowed };
    },

    setEnabled: async (params) => {
      if (!isObject(params) || typeof params.id !== "string" || typeof params.enabled !== "boolean") {
        throw marketError("bad-params", "setEnabled expects { id: string, enabled: boolean }");
      }
      const found = readInstalledPackages(pluginsDir).find((item) => item.id === params.id);
      if (!found) throw marketError("not-found", `Installed plugin ${params.id} was not found`);
      const state = readState(dataDir);
      const revocation = params.enabled ? revocationView(state.revocations, found.id, found.version) : null;
      if (revocation?.level === "disable") {
        throw marketError("revoked", `${found.id}@${found.version} has been revoked and cannot be turned on`, { reasons: revocation.reasons });
      }
      writeInstalledToYml(join(pluginsDir, "plugins.yml"), {
        id: found.id,
        source: found.source,
        official: found.official === true,
        disabled: !params.enabled,
        replaces: found.replaces,
      });
      if (Object.hasOwn(state.revokedDisabled, found.id)) {
        const nextRevokedDisabled = { ...state.revokedDisabled };
        delete nextRevokedDisabled[found.id];
        writeState(dataDir, { ...state, revokedDisabled: nextRevokedDisabled });
      }
      if (onConfigChanged) await onConfigChanged();
      notifyChanged();
      return { id: found.id, enabled: params.enabled };
    },

    uninstall: async (params) => {
      if (!isObject(params) || typeof params.id !== "string" || !params.id) {
        throw marketError("bad-params", "uninstall expects { id: string, removeData?: boolean }");
      }
      const ymlFile = join(pluginsDir, "plugins.yml");
      const registered = readYmlEntries(ymlFile).get(params.id);
      if (registered?.source === "dev" || (registered && registered.source === null && registered.name)) {
        removeInstalledFromYml(ymlFile, params.id);
        if (params.removeData === true) rmSync(dataDirOf(join(pluginsDir, DATA_DIR), params.id), { recursive: true, force: true });
      } else {
        const found = readInstalledPackages(pluginsDir).find((item) => item.id === params.id);
        if (!found) throw marketError("not-found", `Installed plugin ${params.id} was not found`);
        uninstallPackage(pluginsDir, found.id, { removeData: params.removeData === true });
      }
      const state = readState(dataDir);
      if (Object.hasOwn(state.revokedDisabled, params.id) || Object.hasOwn(state.manualSignatures, params.id)) {
        const nextRevokedDisabled = { ...state.revokedDisabled };
        const nextManualSignatures = { ...state.manualSignatures };
        delete nextRevokedDisabled[params.id];
        delete nextManualSignatures[params.id];
        writeState(dataDir, { ...state, revokedDisabled: nextRevokedDisabled, manualSignatures: nextManualSignatures });
      }
      if (params.removeData === true && forgetSecrets) await Promise.resolve(forgetSecrets(params.id)).catch(() => undefined);
      if (forgetApprovalGrant) await Promise.resolve(forgetApprovalGrant(params.id)).catch(() => undefined);
      if (forgetSystemGrant) await Promise.resolve(forgetSystemGrant(params.id)).catch(() => undefined);
      if (onConfigChanged) await onConfigChanged();
      notifyChanged();
      return { id: params.id, removed: true };
    },
  };
}

export const SETTINGS_WINDOW = "settings";
export const SETTINGS_ONLY_METHODS = Object.freeze(["refresh", "installMarket", "installBundle", "installFile", "setManualAllowed", "setEnabled", "uninstall", "dismissAutoUpdated", "setBeta", "errorReports", "setErrorReports", "exportErrorReports", "clearErrorReports", "installAction", "uninstallAction", "tryPackage"]);

export function assertSettingsWindow(method, caller) {
  if (caller?.window === SETTINGS_WINDOW && caller.plugin === undefined) return;
  const who = typeof caller?.plugin === "string" ? `plugin ${caller.plugin}` : typeof caller?.window === "string" ? `window "${caller.window}"` : "an unknown caller";
  throw marketError("forbidden", `market/v1 ${method} only answers the settings window, not ${who}`);
}

export function provideMarketService(ctx, options = {}) {
  const reloadConfig = async () => {
    if (!ctx?.loader || typeof ctx.loader.entries !== "function") return;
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
  });
  const off = service.subscribe((payload) => provider.emit("changed", payload));
  if (typeof ctx.on === "function" && typeof ctx.effect === "function") ctx.effect(() => ctx.on("plugin-base/fault", (plugin, error) => service.recordFault(plugin, error)), "market.v1.errorReports");
  if (typeof ctx.effect === "function") ctx.effect(() => off, "market.v1.changed");
  return service;
}
