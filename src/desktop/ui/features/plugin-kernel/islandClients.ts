import type { ClientEntry, ClientStatus } from "@fuyu/plugin-base/client";

type SettledCheck = (plugin: string) => boolean;

const listeners = new Set<() => void>();
let settledNow: SettledCheck = () => true;

export function clientsSettled(plugin: string, clients: readonly ClientEntry[], status: ReadonlyMap<string, ClientStatus>): boolean {
  return clients
    .filter((entry) => entry.plugin === plugin && entry.window === "island")
    .every((entry) => {
      const state = status.get(entry.id)?.state;
      return state === "running" || state === "failed";
    });
}

export function trackIslandClients(settled: SettledCheck) {
  settledNow = settled;
}

export function islandClientsChanged() {
  for (const listener of [...listeners]) listener();
}

export function islandClientSettled(plugin: string): boolean {
  return settledNow(plugin);
}

export function subscribeIslandClients(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
