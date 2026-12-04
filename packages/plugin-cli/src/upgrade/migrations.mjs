import { compareVersions, isValidRange, minVersion } from "@fuyu/plugin-manifest";
import { APP_LATEST_VERSION } from "../app/engines.mjs";
import { neededVersion, stableNames } from "../compat.mjs";

function enginesFloor(project) {
  const { pkg, appKey } = project;
  const range = pkg.engines?.[appKey];
  if (!APP_LATEST_VERSION || typeof range !== "string" || !isValidRange(range)) return [];
  const lowest = minVersion(range);
  if (lowest === null || compareVersions(lowest, APP_LATEST_VERSION) <= 0) return [];
  const next = `>=${neededVersion(pkg, { appKey }) ?? APP_LATEST_VERSION}`;
  pkg.engines[appKey] = next;
  return [`engines.${appKey} "${range}" -> "${next}": no released Fuyu up to ${APP_LATEST_VERSION} could install the plugin; the new floor is the oldest Fuyu with every interface package.json names`];
}

function graduatedExperimental(project) {
  const { pkg, appKey } = project;
  const list = pkg[appKey]?.experimental;
  if (!Array.isArray(list)) return [];
  const stable = new Set(stableNames());
  const dropped = list.filter((name) => stable.has(name));
  if (dropped.length === 0) return [];
  const kept = list.filter((name) => !stable.has(name));
  if (kept.length > 0) pkg[appKey].experimental = kept;
  else delete pkg[appKey].experimental;
  return [`${appKey}.experimental: removed ${dropped.join(", ")}, which ${dropped.length === 1 ? "is" : "are"} stable now (the market takes no plugin that lists anything there)`];
}

export const MIGRATIONS = Object.freeze([
  Object.freeze({ id: "engines-floor", file: "package.json", run: enginesFloor }),
  Object.freeze({ id: "graduated-experimental", file: "package.json", run: graduatedExperimental }),
]);
