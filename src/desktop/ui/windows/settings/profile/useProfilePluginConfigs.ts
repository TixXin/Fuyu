import { useEffect, useState } from "react";
import type { FuyuProfile, LocalPluginConfig } from "../../../lib/profile/plan.ts";
import { rosterConfigClient } from "../usePluginRoster";

export type ProfilePluginConfigs = Record<string, LocalPluginConfig | undefined>;

export function useProfilePluginConfigs(profile: FuyuProfile): ProfilePluginConfigs | null {
  const [configs, setConfigs] = useState<ProfilePluginConfigs | null>(null);
  useEffect(() => {
    let live = true;
    const ids = profile.plugins.filter((plugin) => plugin.config || plugin.configLocal).map((plugin) => plugin.id);
    void Promise.all(ids.map(async (id) => [id, await rosterConfigClient.get({ id }).catch(() => undefined)] as const)).then((entries) => {
      if (live) setConfigs(Object.fromEntries(entries));
    });
    return () => {
      live = false;
    };
  }, [profile]);
  return configs;
}
