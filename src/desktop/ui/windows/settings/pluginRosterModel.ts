import type { MarketCatalogPlugin, PluginConfigSchema } from "@fuyu/plugin-services";
import type { RosterConfig, RosterItem } from "../../lib/plugin-roster/roster.ts";
import { isSafeStep, planConfig } from "../../utils/pluginConfigMerge.mjs";

export type MissingPlan = {
  install: RosterItem[];
  review: RosterItem[];
  unavailable: RosterItem[];
};

export type RosterClients = {
  getConfig: (id: string) => Promise<{ schema: PluginConfigSchema | null; values: RosterConfig; hasSecrets?: boolean; ignoredKeys?: readonly string[] }>;
  setConfig: (id: string, values: RosterConfig) => Promise<unknown>;
  install: (name: string) => Promise<unknown>;
  setEnabled: (id: string, enabled: boolean) => Promise<unknown>;
};

export class RosterWriteError extends Error {
  fields: string[];
  held: string[];
  reason: unknown;

  constructor(fields: string[], held: string[], reason: unknown) {
    super(`could not write ${fields.join(", ")}`);
    this.reason = reason;
    this.fields = fields;
    this.held = held;
  }
}

export function writeFailure(error: unknown, describe: (error: unknown) => string): string {
  return error instanceof RosterWriteError ? `${error.fields.join(", ")}: ${describe(error.reason)}` : describe(error);
}

export function planMissing(missing: readonly RosterItem[], plugins: readonly MarketCatalogPlugin[], indexLoaded: boolean): MissingPlan {
  const plan: MissingPlan = { install: [], review: [], unavailable: [] };
  for (const item of missing) {
    const plugin = plugins.find((entry) => entry.name === item.id);
    if (!plugin) {
      (indexLoaded ? plan.unavailable : plan.install).push(item);
      continue;
    }
    const candidate = plugin.install ?? plugin.manual;
    if (plugin.revoked || plugin.blocked || !candidate) plan.unavailable.push(item);
    else if (!plugin.install || candidate.confirmation.unreviewed || candidate.trustChange || plugin.revocation) plan.review.push(item);
    else plan.install.push(item);
  }
  return plan;
}

export async function installRosterItem(clients: RosterClients, item: RosterItem, moveAddresses = false): Promise<string[]> {
  let held: string[] = [];
  const refused: RosterWriteError[] = [];
  if (item.config) {
    const plan = planConfig(item.config, await clients.getConfig(item.id).catch(() => undefined), moveAddresses);
    held = plan.held;
    if (Object.keys(plan.values).length > 0) {
      await clients.setConfig(item.id, plan.values).catch((error: unknown) => {
        refused.push(new RosterWriteError(Object.keys(plan.values), plan.held, error));
      });
    }
  }
  await clients.install(item.id);
  if (!item.enabled) await clients.setEnabled(item.id, false);
  if (refused.length > 0) throw refused[0];
  return held;
}

async function writeInSteps(clients: RosterClients, id: string, groups: readonly RosterConfig[], agreed: RosterConfig | null): Promise<string[]> {
  const left: string[] = [];
  for (const group of groups) {
    const written = await clients
      .getConfig(id)
      .then(async (now) => isSafeStep(group, now, group === agreed) && (await clients.setConfig(id, group).then(() => true)))
      .catch(() => false);
    if (!written) left.push(...Object.keys(group));
  }
  return left;
}

export async function applyRosterConfig(clients: RosterClients, item: RosterItem, running: boolean, moveAddresses = false): Promise<string[]> {
  if (!item.config) return [];
  const entry = await clients.getConfig(item.id);
  const { values, held } = planConfig(item.config, entry, moveAddresses);
  const changed = Object.fromEntries(Object.entries(values).filter(([field, value]) => !entry.schema || JSON.stringify(entry.values[field]) !== JSON.stringify(value)));
  const fields = Object.keys(changed);
  if (fields.length === 0) return held;
  const whole = await clients.setConfig(item.id, changed).then(() => null, (error: unknown) => ({ error }));
  if (whole) {
    const waited = moveAddresses ? planConfig(item.config, entry).held.filter((field) => fields.includes(field)) : [];
    const pick = (names: readonly string[]) => Object.fromEntries(names.map((name) => [name, changed[name]]));
    const agreed = waited.length > 0 ? pick(waited) : null;
    const groups = [...(agreed ? [agreed] : []), ...fields.filter((field) => !waited.includes(field)).map((field) => pick([field]))];
    const left = entry.schema && groups.length > 1 ? await writeInSteps(clients, item.id, groups, agreed) : fields;
    if (left.length > 0) throw new RosterWriteError(fields.filter((field) => left.includes(field)), held, whole.error);
  }
  if (entry.schema || !running) return held;
  await clients.setEnabled(item.id, false);
  await clients.setEnabled(item.id, true);
  return held;
}
