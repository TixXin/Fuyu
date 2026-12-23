import { useEffect } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { listenIslandPluginPageRequest, listenIslandPluginRequest, reportIslandPageRefusal } from "../../features/plugin-kernel/api";
import { dormantSlotOf, wakePluginClient } from "../../features/plugin-kernel/dormantSlots";
import { answerIslandRequest, openOwnIslandPage } from "../../features/plugin-kernel/islandControl";
import { pluginRuntime } from "../../features/plugin-kernel/runtime";

const HOST_READY_MS = 10_000;

async function hostConnection() {
  const runtime = await pluginRuntime("island");
  if (!runtime || !(await runtime.connection.ready(HOST_READY_MS))) throw new Error("the plugin host is not connected");
  return runtime.connection;
}

async function answer(request: unknown) {
  const connection = await hostConnection();
  await answerIslandRequest(request, (method, params) => connection.call(method, params));
}

async function openPage(pluginId: string, page?: string) {
  await hostConnection();
  if (dormantSlotOf(pluginId)?.slots.includes("island.page/v1")) {
    await openOwnIslandPage(pluginId);
    void wakePluginClient(pluginId, "island");
    if (!page || page === pluginId) return;
  }
  await openOwnIslandPage(pluginId, page);
}

function follow(listening: Promise<UnlistenFn>): () => void {
  let unlisten: UnlistenFn | null = null;
  let cancelled = false;
  void listening
    .then((stop) => {
      if (cancelled) stop();
      else unlisten = stop;
    })
    .catch((error: unknown) => console.error("Failed to listen for plugin pages asking for the island", error));
  return () => {
    cancelled = true;
    unlisten?.();
  };
}

export function usePluginIslandRequests() {
  useEffect(
    () =>
      follow(
        listenIslandPluginRequest((request) => {
          void answer(request).catch((error: unknown) => console.error("Failed to answer a plugin that asked for the island", error));
        }),
      ),
    [],
  );

  useEffect(
    () =>
      follow(
        listenIslandPluginPageRequest(({ pluginId, page }) => {
          void openPage(pluginId, page).catch((error: unknown) => {
            console.error(`Failed to open ${pluginId} on the island`, error);
            return reportIslandPageRefusal(pluginId);
          }).catch((error: unknown) => console.error("Failed to say that an island page did not open", error));
        }),
      ),
    [],
  );
}
