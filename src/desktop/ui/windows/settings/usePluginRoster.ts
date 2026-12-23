import { useEffect, useMemo, useState } from "react";
import { pluginConfigV1, type MarketCatalogSnapshot } from "@fuyu/plugin-services";
import { windowServices } from "../../features/plugin-kernel/services";
import { rosterGaps, type InstalledPlugin } from "../../lib/plugin-roster/roster";
import { declaredLocalKeys } from "../../utils/pluginConfigKeys.mjs";
import { planConfig } from "../../utils/pluginConfigMerge.mjs";
import { loadRoster, loadRosterLocal, subscribeRoster } from "../../lib/plugin-roster/storage";

export const rosterConfigClient = windowServices.get(pluginConfigV1);

type HereConfig = Awaited<ReturnType<typeof rosterConfigClient.get>>;
const NOTHING: Record<string, HereConfig> = {};

const readStored = () => ({ roster: loadRoster(), local: loadRosterLocal() });

export function usePluginRoster(snapshot: MarketCatalogSnapshot | null) {
  const [{ roster, local }, setStored] = useState(readStored);
  const [configs, setConfigs] = useState(NOTHING);
  const [asked, setAsked] = useState(0);
  useEffect(() => subscribeRoster(() => setStored(readStored())), []);
  const wanted = useMemo(
    () => (snapshot?.installed ?? []).filter((plugin) => plugin.source === "market" && roster.some((item) => item.id === plugin.id && item.config)).map((plugin) => plugin.id).join("\n"),
    [roster, snapshot],
  );
  useEffect(() => {
    if (wanted === "") return;
    let live = true;
    const ids = wanted.split("\n");
    const load = () =>
      void Promise.all(ids.map(async (id) => [id, await rosterConfigClient.get({ id }).catch(() => null)] as const))
        .then((entries) => {
          if (live) setConfigs(Object.fromEntries(entries.filter((entry): entry is [string, HereConfig] => entry[1] !== null)));
        })
        .catch(() => undefined);
    load();
    const off = rosterConfigClient.on("changed", load);
    return () => {
      live = false;
      void off();
    };
  }, [wanted, snapshot, asked]);
  const installed = useMemo<InstalledPlugin[]>(
    () => (snapshot?.installed ?? []).map(({ id, source, enabled }) => ({ id, source, enabled, config: configs[id]?.values ?? null, localKeys: declaredLocalKeys(configs[id]?.schema), schema: configs[id]?.schema, ignoredKeys: configs[id]?.ignoredKeys })),
    [configs, snapshot],
  );
  const gaps = useMemo(() => rosterGaps(snapshot ? roster : [], local, installed), [installed, local, roster, snapshot]);
  const plans = useMemo(
    () => gaps.differing.map((item) => {
      const agreed = planConfig(item.config ?? {}, configs[item.id], true);
      return { item, keys: planConfig(item.config ?? {}, configs[item.id]).held, here: configs[item.id]?.values ?? {}, there: agreed.values, kept: agreed.kept };
    }),
    [configs, gaps],
  );
  return { gaps, installed, plans, reload: () => setAsked((count) => count + 1) };
}
