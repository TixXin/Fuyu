import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export function openIslandEntry(event: string, payload?: unknown): Promise<boolean> {
  return invoke<boolean>("open_island_entry", { event, payload: payload ?? null });
}

export async function listenIslandEntry<T = unknown>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  const unlisten = await listen<T>(event, ({ payload }) => handler(payload));
  void Promise.resolve(invoke<T[] | undefined>("take_island_entries", { event }))
    .then((waiting) => (Array.isArray(waiting) ? waiting.forEach((payload) => handler(payload)) : undefined))
    .catch((error: unknown) => console.error("Failed to read what was waiting for the island", error));
  return unlisten;
}
