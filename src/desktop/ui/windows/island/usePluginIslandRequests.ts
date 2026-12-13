import { useEffect } from "react";
import { listenIslandPluginRequest } from "../../features/plugin-kernel/api";
import { answerIslandRequest } from "../../features/plugin-kernel/islandControl";
import { pluginRuntime } from "../../features/plugin-kernel/runtime";

const HOST_READY_MS = 10_000;

async function answer(request: unknown) {
  const runtime = await pluginRuntime("island");
  if (!runtime || !(await runtime.connection.ready(HOST_READY_MS))) throw new Error("the plugin host is not connected");
  await answerIslandRequest(request, (method, params) => runtime.connection.call(method, params));
}

export function usePluginIslandRequests() {
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    void listenIslandPluginRequest((request) => {
      void answer(request).catch((error: unknown) => console.error("Failed to answer a plugin that asked for the island", error));
    })
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((error: unknown) => console.error("Failed to listen for plugins asking for the island", error));
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
}
