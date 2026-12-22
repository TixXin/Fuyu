import { applyRevocationsToDir } from "../../../../../../packages/plugin-cli/src/installer.mjs";
import { mergeAutoUpdated } from "./marketAutoUpdated.mjs";
import { readInstalledPackages, readState, toTimestamp, writeState } from "./marketStore.mjs";
import { pausedSources } from "./marketUpdatePause.mjs";

export function createPrivateStage({ dataDir, pluginsDir, privates, runSilentAutoUpdates, nowFn, onConfigChanged }) {
  const disableRevoked = (revocations, revokedDisabled, now) => {
    const before = readInstalledPackages(pluginsDir);
    const byId = new Map(before.map((item) => [item.id, item]));
    const ids = applyRevocationsToDir(pluginsDir, revocations, { installed: before }).disabled;
    const next = { ...revokedDisabled };
    for (const id of ids) {
      const prev = byId.get(id);
      if (prev && (!next[id] || next[id].version !== prev.version)) next[id] = { wasEnabled: prev.enabled, version: prev.version, at: toTimestamp(now) };
    }
    return { revokedDisabled: next, disabled: ids.length };
  };

  const run = async ({ fetch = true, only = null, autoUpdate = true } = {}) => {
    const now = nowFn();
    const results = fetch ? await privates.refreshAll(only) : [];
    const catalog = privates.compose();
    const state = readState(dataDir);
    let { revokedDisabled, disabled } = results.some((result) => result.revocationsUpdated)
      ? disableRevoked(catalog.revocationsPinned, state.revokedDisabled, now)
      : { revokedDisabled: state.revokedDisabled, disabled: 0 };
    let trustedAuthors = state.trustedAuthors;
    let pins = state.pluginSources;
    let upgraded = [];
    if (autoUpdate) {
      const res = await runSilentAutoUpdates({ doc: null, revocations: catalog.revocations, trustedAuthors, revokedDisabled, beta: state.beta, now, pins, docFor: catalog.viewFor, privateOnly: true, paused: pausedSources(state, catalog.loaded) });
      upgraded = res.upgraded;
      trustedAuthors = res.trustedAuthors;
      revokedDisabled = res.revokedDisabled;
      pins = res.pins;
    }
    if (disabled > 0 || upgraded.length > 0) {
      writeState(dataDir, {
        ...state,
        trustedAuthors,
        revokedDisabled,
        pluginSources: pins,
        autoUpdated: upgraded.length > 0 ? mergeAutoUpdated(readState(dataDir).autoUpdated, upgraded, toTimestamp(now)) : state.autoUpdated,
      });
      if (onConfigChanged) await onConfigChanged();
    }
    return { results, upgraded, disabled };
  };

  return { run };
}
