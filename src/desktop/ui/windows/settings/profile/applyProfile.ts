import { commandsV1, type MarketCatalogSnapshot } from "@fuyu/plugin-services";
import { setBuiltinConfig, switchBuiltinPlugin } from "../../../features/plugin-kernel/builtinSwitches";
import { windowServices } from "../../../features/plugin-kernel/services";
import { isBackupKey, type BackupKey } from "../../../lib/settings-backup/backup.ts";
import { restoreBackup } from "../../../lib/settings-backup/storage.ts";
import type { ProfilePlan, ProfilePlugin } from "../../../lib/profile/plan.ts";
import type { RosterItem } from "../../../lib/plugin-roster/roster.ts";
import { marketClient } from "../pluginMarketActions";
import { applyRosterConfig, installRosterItem, planMissing, RosterWriteError, writeFailure, type RosterClients } from "../pluginRosterModel";
import { rosterConfigClient } from "../usePluginRoster";

const commandsClient = windowServices.get(commandsV1);

const clients: RosterClients = {
  getConfig: (id) => rosterConfigClient.get({ id }),
  setConfig: (id, values) => rosterConfigClient.set({ id, values: values as Parameters<typeof rosterConfigClient.set>[0]["values"] }),
  install: (name) => marketClient.installMarket({ name }),
  setEnabled: (id, enabled) => marketClient.setEnabled({ id, enabled }),
};

export type ApplyOutcome = { review: string[]; unavailable: string[]; kept: string[]; failed: string[] };

const rosterItem = (plugin: ProfilePlugin): RosterItem => ({
  id: plugin.id,
  source: plugin.source,
  enabled: plugin.enabled,
  ...(plugin.config ? { config: plugin.config } : {}),
  ...(plugin.configOmitted ? { configOmitted: plugin.configOmitted } : {}),
});

export function applySteps(plan: ProfilePlan): number {
  return (Object.keys(plan.writes).length > 0 ? 1 : 0) + plan.builtins.length + plan.install.length + plan.switches.length + plan.configs.length + plan.shortcuts.length;
}

export async function applyProfilePlan(
  plan: ProfilePlan,
  catalog: MarketCatalogSnapshot | null,
  describe: (error: unknown) => string,
  progress: (done: number) => void,
  movedAddresses: ReadonlySet<string>,
  nothingWritten: string,
): Promise<ApplyOutcome> {
  const outcome: ApplyOutcome = { review: [], unavailable: [], kept: [], failed: [] };
  let done = 0;
  const noteHeld = (id: string, held: readonly string[]) => {
    if (held.length > 0) outcome.kept.push(id);
  };
  const step = async (label: string, run: () => Promise<unknown>) => {
    try {
      await run();
    } catch (error) {
      if (error instanceof RosterWriteError) noteHeld(label, error.held);
      outcome.failed.push(`${label}: ${writeFailure(error, describe, nothingWritten)}`);
    }
    done += 1;
    progress(done);
  };
  const writes = Object.fromEntries(Object.entries(plan.writes).filter(([key]) => isBackupKey(key))) as Partial<Record<BackupKey, string>>;
  if (Object.keys(plan.writes).length > 0) await step("settings", async () => restoreBackup(writes));
  for (const change of plan.builtins) {
    await step(change.id, async () => {
      if (change.enabled !== null) await switchBuiltinPlugin(change.id, change.enabled);
      for (const [key, value] of change.config) await setBuiltinConfig(change.id, key, value);
    });
  }
  if (plan.install.length > 0) {
    const fresh = catalog && catalog.updatedAt !== null ? catalog : await marketClient.refresh().catch(() => catalog);
    const split = planMissing(plan.install.map(rosterItem), fresh?.plugins ?? [], fresh !== null && fresh.updatedAt !== null);
    outcome.review = split.review.map((item) => item.id);
    outcome.unavailable = split.unavailable.map((item) => item.id);
    done += split.review.length + split.unavailable.length;
    for (const item of split.install) await step(item.id, async () => noteHeld(item.id, await installRosterItem(clients, item, movedAddresses.has(item.id))));
  }
  for (const change of plan.switches) await step(change.id, () => clients.setEnabled(change.id, change.enabled));
  for (const plugin of plan.configs) await step(plugin.id, async () => noteHeld(plugin.id, await applyRosterConfig(clients, rosterItem(plugin), plugin.enabled, movedAddresses.has(plugin.id))));
  for (const shortcut of plan.shortcuts) {
    await step(`${shortcut.plugin} ${shortcut.command}`, () => commandsClient.setKeybinding({ plugin: shortcut.plugin, command: shortcut.command, keybinding: shortcut.keybinding }));
  }
  progress(done);
  return outcome;
}
