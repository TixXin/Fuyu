export const OFFICIAL_SOURCE_ID = "official";

export const pinIdOf = (pins, name) => pins?.[name]?.id ?? OFFICIAL_SOURCE_ID;

export const sourceIdOfPlugin = (plugin) => plugin?.privateSource?.id ?? OFFICIAL_SOURCE_ID;

export const originOf = (plugin) => (plugin?.privateSource ? { id: plugin.privateSource.id, name: plugin.privateSource.name } : null);

export const pinnedOrigin = (pins, name) => pins?.[name] ?? { id: OFFICIAL_SOURCE_ID, name: OFFICIAL_SOURCE_ID };

export function pinsAfter(pins, steps) {
  const next = { ...pins };
  for (const step of steps) {
    const origin = originOf(step.pluginEntry);
    if (origin) next[step.pluginEntry.name] = origin;
    else delete next[step.pluginEntry.name];
  }
  return next;
}

export function pinMismatch(installed, plugin, pins) {
  return Boolean(installed) && installed.source === "market" && pinIdOf(pins, plugin.name) !== sourceIdOfPlugin(plugin);
}
