import { compareVersions, isPrerelease, selectVersions } from "../../../../../../packages/plugin-market/src/index.mjs";

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function normalizeBeta(raw) {
  if (!isObject(raw)) return {};
  const out = {};
  for (const [name, on] of Object.entries(raw)) if (on === true && name) out[name] = true;
  return out;
}

export const betaOf = (state, name) => state?.beta?.[name] === true;

export function betaView(plugin, selected, options, subscribed) {
  const versions = plugin?.versions ?? [];
  if (!versions.some((entry) => isPrerelease(entry.version))) return { subscribed, available: null };
  const pool = subscribed ? selected : selectVersions(plugin, { ...options, prerelease: true });
  const top = pool.manual?.entry ?? pool.install?.entry ?? null;
  const stable = selectVersions(plugin, { ...options, prerelease: false });
  const stableTop = stable.manual?.entry ?? stable.install?.entry ?? null;
  const beats = top && isPrerelease(top.version) && (!stableTop || compareVersions(top.version, stableTop.version) > 0);
  return { subscribed, available: beats ? top.version : null };
}
