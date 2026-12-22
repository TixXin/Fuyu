import { OFFICIAL_SOURCE_ID, pinIdOf } from "./marketSourcePins.mjs";

export const QUIET_PAUSE_MS = 24 * 60 * 60 * 1000;
const PASSING_WARNINGS = Object.freeze(["network", "behind"]);

export function warningSince(previous, warning, at) {
  if (!warning) return null;
  return previous.revocationWarning && previous.revocationWarningSince !== null ? previous.revocationWarningSince : at;
}

const sourcesOf = (official, loaded) => [
  { id: OFFICIAL_SOURCE_ID, name: OFFICIAL_SOURCE_ID, state: official },
  ...loaded.map((entry) => ({ id: entry.source.id, name: entry.source.name, state: entry.state })),
];

export function pausedSources(official, loaded) {
  return new Set(sourcesOf(official, loaded).filter(({ state }) => state.revocationWarning).map(({ id }) => id));
}

export function pauseNotices({ official, loaded, installed, now }) {
  const used = new Set(installed.filter((item) => item.source === "market").map((item) => pinIdOf(official.pluginSources, item.id)));
  return sourcesOf(official, loaded).flatMap(({ id, name, state }) => {
    const { revocationWarning: reason, revocationWarningSince: since } = state;
    if (!reason || since === null || !used.has(id)) return [];
    const passing = PASSING_WARNINGS.includes(reason);
    return passing && now - since < QUIET_PAUSE_MS ? [] : [{ id, name, reason, since }];
  });
}
