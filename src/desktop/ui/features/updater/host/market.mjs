import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { compareVersions, selectVersions } from "../../../../../../packages/plugin-market/src/index.mjs";
import { DATA_DIR, dataDirOf } from "../../../../../../packages/plugin-base/src/host/data.mjs";
import { applyRevocationsToDir, removeInstalledFromYml, uninstallPackage, writeInstalledToYml } from "../../../../../../packages/plugin-cli/src/installer.mjs";
import { createMarketActions } from "./marketActions.mjs";
import { createBetaMethods } from "./marketBetaMethods.mjs";
import { createErrorReportMethods } from "./marketErrorReports.mjs";
import { betaOf } from "./marketBeta.mjs";
import { dismissAutoUpdated, mergeAutoUpdated } from "./marketAutoUpdated.mjs";
import { getMarketPluginDetails } from "./marketDetails.mjs";
import { createBundleInstaller } from "./marketBundles.mjs";
import { planRequiredDependencies } from "./marketDependencies.mjs";
import { fetchVerifiedIndex } from "./marketIndex.mjs";
import { createMarketInstaller, createOfflineBatchInstaller } from "./marketInstall.mjs";
import { createPrivateMethods } from "./marketPrivateMethods.mjs";
import { createPrivateStage } from "./marketPrivateStage.mjs";
import { pickPlugin } from "./marketSourceCatalog.mjs";
import { createPrivateSources } from "./marketSourceMethods.mjs";
import { originOf, pinMismatch, pinnedOrigin, pinsAfter, sourceIdOfPlugin } from "./marketSourcePins.mjs";
import { createMarketMedia } from "./marketMedia.mjs";
import { createManualPackageHandler } from "./marketPackageSignature.mjs";
import { forgetPluginGrants, pickPluginForgets } from "./marketSignerChange.mjs";
import { createMarketTry } from "./marketTry.mjs";
import { readSignedCachedIndex, reconcileOfficialMarketFlags } from "./marketOfficialMigration.mjs";
import { attachStage1MigrationSnapshot, clearMigrationTargetUninstalled, markMigrationTargetUninstalled, reconcileBuiltinMigrationsFromMarket } from "./builtinMigrationSync.mjs";
import { REVOKED_FILE, REVOKED_SIG_FILE, refreshRevocations } from "./marketRevocations.mjs";
import { createMarketDownloader, MIRRORS_FILE_NAME } from "./marketSources.mjs";
import { warningSince } from "./marketUpdatePause.mjs";
import {
  INDEX_FILE, INDEX_SIG_FILE, applyMapDiff, buildMarketSnapshot, confirmationFromManifest, detectTrustChange, isObject,
  marketError, parseAppVersionFromArgv, readInstalledPackages, readState, readYmlEntries, readVerifiedCachedIndex,
  resolvePinnedAuthor, revocationView, toTimestamp, updateState, writeState,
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
  const forgets = pickPluginForgets(options);
  const listeners = new Set();

  const notifyProgress = typeof options.onInstallProgress === "function" ? options.onInstallProgress : () => undefined;
  const notifyChanged = () => {
    for (const fn of [...listeners]) fn({});
  };
  const mirrorsFile = options.mirrorsFile ?? join(dirname(pluginsDir), MIRRORS_FILE_NAME);
  const direct = new Set();
  const downloader = createMarketDownloader({ fetchImpl, now: () => toTimestamp(nowFn()), mirrorsFile, policy: options.mirrorPolicy ?? null, directOnly: (url) => direct.has(url) });
  const privates = createPrivateSources({ dataDir, pluginsDir, sourcesFile: options.sourcesFile, trust, downloader, direct, nowFn });
  const snapshot = () => attachStage1MigrationSnapshot(buildMarketSnapshot({ dataDir, pluginsDir, appVersion, platform, trust, now: nowFn(), lastSource: downloader.last(), catalog: privates.compose() }), pluginsDir, options.migrationSpecs);
  const media = createMarketMedia({ dataDir, downloader, readDoc: () => privates.compose().doc });
  const tryPackages = createMarketTry({ dataDir, downloader, context: () => { const catalog = privates.compose(); return { doc: catalog.doc, appVersion, platform, now: nowFn(), revocations: catalog.revocations }; } });
  const marketActions = createMarketActions({
    dataDir, downloader, appVersion, platform, actions: options.actions ?? null, notify: () => notifyChanged(),
    context: () => ({ doc: readVerifiedCachedIndex(dataDir, trust, nowFn()).doc, now: nowFn(), revocations: readState(dataDir).revocations }),
  });
  const withActions = marketActions.withCatalog;

  const errorReports = createErrorReportMethods({ dataDir, pluginsDir, appVersion, platform, fetchImpl, now: () => toTimestamp(nowFn()) });
  const { verifyMarketStep, downloadAndInstallSteps, runSilentAutoUpdates } = createMarketInstaller({ pluginsDir, appVersion, platform, downloader });
  const stage = createPrivateStage({ dataDir, pluginsDir, privates, runSilentAutoUpdates, nowFn, onConfigChanged });

  const announceInstalled = async () => {
    if (onConfigChanged) await onConfigChanged();
    notifyChanged();
  };
  const manualHandler = createManualPackageHandler({ dataDir, pluginsDir, appVersion, trust, nowFn, announceInstalled, forgets });
  const offlineBatch = createOfflineBatchInstaller({ dataDir, pluginsDir, appVersion, trust, nowFn, announceInstalled, forgets });

  const installOne = async (params, { announce = true } = {}) => {
    if (!isObject(params) || typeof params.name !== "string" || !params.name || (params.source !== undefined && typeof params.source !== "string")) {
      throw marketError("bad-params", "installMarket expects { name, version?, source? }");
    }
    const state = readState(dataDir);
    const now = nowFn();
    const catalog = privates.compose();
    const pluginEntry = pickPlugin(catalog, params.name, params.source ?? null);
    if (!pluginEntry) {
      if (!catalog.doc) throw marketError(catalog.officialError ?? "no-index", "Market index is not available; refresh first");
      throw marketError("not-found", `Plugin ${params.name} is not in the market index`);
    }
    const revocations = catalog.revocations;
    let versionEntry = null;
    if (typeof params.version === "string" && params.version) {
      versionEntry = pluginEntry.versions.find((item) => item.version === params.version) ?? null;
    } else {
      const selected = selectVersions(pluginEntry, { fuyuVersion: appVersion, platform, now, revocations, prerelease: betaOf(state, pluginEntry.name) });
      versionEntry = selected.install?.entry ?? selected.manual?.entry ?? null;
    }
    if (!versionEntry) throw marketError("not-found", `No matching version found for ${params.name}`);

    const installedById = new Map(readInstalledPackages(pluginsDir).map((item) => [item.id, item]));
    const currentInst = installedById.get(pluginEntry.name) ?? null;
    if (pinMismatch(currentInst, pluginEntry, state.pluginSources)) {
      const pinned = pinnedOrigin(state.pluginSources, pluginEntry.name);
      throw marketError("source-conflict", `${pluginEntry.name} is installed from ${pinned.name}; uninstall it before taking it from another source`, { pinned, requested: originOf(pluginEntry) ?? { id: "official", name: "official" } });
    }
    const currentPin = currentInst ? resolvePinnedAuthor(pluginEntry, currentInst.version, state.trustedAuthors) : null;
    const isUpgrade = Boolean(currentInst) && compareVersions(versionEntry.version, currentInst.version) > 0;
    const trustChange = isUpgrade ? detectTrustChange(pluginEntry, versionEntry, currentPin) : null;

    const origin = originOf(pluginEntry);
    const depPlan = planRequiredDependencies({ doc: catalog.viewFor(sourceIdOfPlugin(pluginEntry)), rootName: pluginEntry.name, rootEntry: versionEntry, installedById, appVersion, platform, now, revocations, strict: true, pins: state.pluginSources });
    const steps = [...depPlan.map((dep) => verifyMarketStep(dep.plugin, dep.entry)), verifyMarketStep(pluginEntry, versionEntry)];
    const onProgress = (progress) => notifyProgress({ name: pluginEntry.name, ...progress });
    const { lastInstalled, trustedAuthors } = await downloadAndInstallSteps(steps, revocations, state.trustedAuthors, null, {
      onProgress,
      starting: announce,
    });
    const nextRevokedDisabled = { ...state.revokedDisabled };
    const nextManualSignatures = { ...state.manualSignatures };
    for (const step of steps) {
      delete nextRevokedDisabled[step.pluginEntry.name];
      delete nextManualSignatures[step.pluginEntry.name];
    }
    updateState(dataDir, state, (cur) => ({
      trustedAuthors: applyMapDiff(cur.trustedAuthors, state.trustedAuthors, trustedAuthors),
      manualSignatures: applyMapDiff(cur.manualSignatures, state.manualSignatures, nextManualSignatures),
      revokedDisabled: applyMapDiff(cur.revokedDisabled, state.revokedDisabled, nextRevokedDisabled),
      pluginSources: pinsAfter(cur.pluginSources, steps),
    }));
    clearMigrationTargetUninstalled(pluginsDir, lastInstalled.id, options.migrationSpecs, () => toTimestamp(nowFn()));
    if (announce) await announceInstalled();
    return {
      id: lastInstalled.id,
      version: lastInstalled.version,
      source: "market",
      sha256: lastInstalled.sha256,
      ...(origin ? { origin } : {}),
      confirmation: confirmationFromManifest(versionEntry.manifest, { unreviewed: Boolean(origin), official: pluginEntry.publisher?.official === true, trustChange, requiredPlugins: depPlan.map((dep) => dep.name), origin }),
    };
  };

  const installBundle = createBundleInstaller({
    snapshot,
    installOne,
    installedIds: () => new Set(readInstalledPackages(pluginsDir).map((item) => item.id)),
    afterInstall: announceInstalled,
    fail: marketError,
  });

  const methods = {
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },

    catalog: async () => withActions(snapshot()),

    ...marketActions.methods,

    ...createBetaMethods({ dataDir, notify: notifyChanged }),

    ...errorReports.methods,

    recordFault: errorReports.recordFault,

    details: (params) => { const catalog = privates.compose(); return getMarketPluginDetails(params, { dataDir, pluginsDir, appVersion, platform, trust, downloader, now: nowFn(), doc: catalog.doc, revocations: catalog.revocations }); },

    media: (params) => media.get(params),
    tryPackage: (params) => tryPackages.get(params),

    autoUpdate: async () => {
      const state = readState(dataDir);
      const now = nowFn();
      const { doc } = readVerifiedCachedIndex(dataDir, trust, now, state.lastIndexSerial);
      if (!doc || state.revocationWarning) {
        await stage.run({ fetch: false });
        return withActions(snapshot());
      }
      const actionUpgrades = await marketActions.sync(doc, { now, revocations: state.revocations, update: true });
      const { upgraded: pluginUpgrades, trustedAuthors, revokedDisabled } = await runSilentAutoUpdates({
        doc,
        revocations: state.revocations,
        trustedAuthors: state.trustedAuthors,
        revokedDisabled: state.revokedDisabled,
        beta: state.beta,
        now,
        pins: state.pluginSources,
      });
      const upgraded = [...pluginUpgrades, ...actionUpgrades];
      if (upgraded.length > 0) {
        updateState(dataDir, state, (cur) => ({ trustedAuthors: applyMapDiff(cur.trustedAuthors, state.trustedAuthors, trustedAuthors), revokedDisabled: applyMapDiff(cur.revokedDisabled, state.revokedDisabled, revokedDisabled), autoUpdated: mergeAutoUpdated(cur.autoUpdated, upgraded, toTimestamp(now)) }));
        if (onConfigChanged && pluginUpgrades.length > 0) await onConfigChanged();
        notifyChanged();
      }
      const privateRes = await stage.run({ fetch: false });
      if (privateRes.upgraded.length > 0 || privateRes.disabled > 0) notifyChanged();
      return withActions(snapshot());
    },

    reconcileOfficial: async () => {
      const state = readState(dataDir);
      const doc = readSignedCachedIndex(dataDir, trust, nowFn());
      const migrated = reconcileOfficialMarketFlags({ pluginsDir, doc, trustedAuthors: state.trustedAuthors });
      await reconcileBuiltinMigrationsFromMarket({ pluginsDir, specs: options.migrationSpecs, doc, installOne: state.revocationWarning ? null : installOne, onConfigChanged, nowFn: () => toTimestamp(nowFn()) });
      if (migrated.length > 0) {
        await Promise.resolve();
        if (onConfigChanged) await onConfigChanged();
        notifyChanged();
      }
      return migrated;
    },

    refreshOfficial: async (params = {}) => {
      const shouldAutoUpdate = !isObject(params) || params.autoUpdate !== false;
      const state = readState(dataDir);
      const now = nowFn();
      const fetched = await fetchVerifiedIndex({ downloader, indexUrl, trust, lastSerial: state.lastIndexSerial ?? undefined, now });
      const opened = { doc: fetched.doc };
      const revoked = await refreshRevocations({ downloader, revokedUrl, trust, saved: state.revocations, now, index: opened.doc });
      const nextRevocations = revoked.revocations;
      const autoUpdating = shouldAutoUpdate && !revoked.warning;

      mkdirSync(dataDir, { recursive: true });
      writeFileSync(join(dataDir, INDEX_FILE), fetched.text, "utf8");
      writeFileSync(join(dataDir, INDEX_SIG_FILE), `${JSON.stringify(fetched.signature, null, 2)}\n`, "utf8");
      if (revoked.text && revoked.signature) {
        writeFileSync(join(dataDir, REVOKED_FILE), revoked.text, "utf8");
        writeFileSync(join(dataDir, REVOKED_SIG_FILE), `${JSON.stringify(revoked.signature, null, 2)}\n`, "utf8");
      }
      updateState(dataDir, state, (cur) => ({
        lastIndexSerial: opened.doc.serial,
        revocations: nextRevocations,
        updatedAt: toTimestamp(now),
        lastError: null,
        revocationWarning: revoked.warning,
        revocationWarningSince: warningSince(cur, revoked.warning, toTimestamp(now)),
        lastSource: downloader.last() ?? cur.lastSource,
      }));
      if (state.updatedAt === null) notifyChanged();
      const migratedOfficial = reconcileOfficialMarketFlags({ pluginsDir, doc: opened.doc, trustedAuthors: state.trustedAuthors });
      await reconcileBuiltinMigrationsFromMarket({ pluginsDir, specs: options.migrationSpecs, doc: opened.doc, installOne: revoked.warning ? null : installOne, onConfigChanged, nowFn: () => toTimestamp(nowFn()) });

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
      if (autoUpdating) {
        const autoRes = await runSilentAutoUpdates({
          doc: opened.doc,
          revocations: nextRevocations,
          trustedAuthors: nextTrustedAuthors,
          revokedDisabled: nextRevokedDisabled,
          beta: state.beta,
          now,
          pins: state.pluginSources,
        });
        upgraded = autoRes.upgraded;
        nextTrustedAuthors = autoRes.trustedAuthors;
        nextRevokedDisabled = autoRes.revokedDisabled;
      }
      const actionUpgrades = await marketActions.sync(opened.doc, { now, revocations: nextRevocations, update: autoUpdating });

      updateState(dataDir, state, (cur) => ({
        trustedAuthors: applyMapDiff(cur.trustedAuthors, state.trustedAuthors, nextTrustedAuthors),
        revokedDisabled: applyMapDiff(cur.revokedDisabled, state.revokedDisabled, nextRevokedDisabled),
        lastSource: downloader.last() ?? cur.lastSource,
        autoUpdated: mergeAutoUpdated(cur.autoUpdated, [...upgraded, ...actionUpgrades], toTimestamp(now)),
      }));
      if ((disabledCount > 0 || upgraded.length > 0 || migratedOfficial.length > 0) && onConfigChanged) await onConfigChanged();
      notifyChanged();
      const next = snapshot();
      void media.refreshed(privates.compose().doc ?? opened.doc, next.plugins);
      return withActions(next);
    },

    inspectPackage: (params) => manualHandler.inspectPackage(params),
    inspectPackages: (params) => offlineBatch.inspectPackages(params),
    installMarket: (params) => installOne(params),
    installBundle,
    installFile: (params) => manualHandler.installFile(params),
    installFiles: (params) => offlineBatch.installFiles(params),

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
      const revocation = params.enabled ? revocationView(privates.compose().revocations, found.id, found.version) : null;
      if (revocation?.level === "disable") {
        throw marketError("revoked", `${found.id}@${found.version} has been revoked and cannot be turned on`, { reasons: revocation.reasons });
      }
      writeInstalledToYml(join(pluginsDir, "plugins.yml"), {
        id: found.id,
        source: found.source,
        official: found.official === true,
        unreviewed: found.unreviewed === true,
        verified: found.verified === true,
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
      if (Object.hasOwn(state.revokedDisabled, params.id) || Object.hasOwn(state.manualSignatures, params.id) || Object.hasOwn(state.pluginSources, params.id)) {
        const nextRevokedDisabled = { ...state.revokedDisabled };
        const nextManualSignatures = { ...state.manualSignatures };
        const nextPluginSources = { ...state.pluginSources };
        delete nextRevokedDisabled[params.id];
        delete nextManualSignatures[params.id];
        delete nextPluginSources[params.id];
        writeState(dataDir, { ...state, revokedDisabled: nextRevokedDisabled, manualSignatures: nextManualSignatures, pluginSources: nextPluginSources });
      }
      await forgetPluginGrants(forgets, params.id, { secrets: params.removeData === true });
      markMigrationTargetUninstalled(pluginsDir, params.id, options.migrationSpecs, () => toTimestamp(nowFn()));
      if (onConfigChanged) await onConfigChanged({ removedId: params.id });
      notifyChanged();
      return { id: params.id, removed: true };
    },
  };

  const { refreshOfficial, ...service } = methods;

  return {
    ...service,
    ...createPrivateMethods({ privates, stage, notifyChanged, media, snapshot, withActions, refreshOfficial }),
  };
}

export { OFFLINE_IMPORT_METHODS, OFFLINE_IMPORT_WINDOWS, ONBOARDING_MARKET_METHODS, ONBOARDING_WINDOW, SETTINGS_ONLY_METHODS, SETTINGS_WINDOW, TRUSTED_MARKET_WINDOWS, assertOfflineImportWindow, assertSettingsWindow, provideMarketService } from "./marketProvider.mjs";
