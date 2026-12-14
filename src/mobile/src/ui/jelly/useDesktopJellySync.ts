import { useEffect } from "react";
import { useConnection } from "../../core/useConnection.ts";
import { useRpc } from "../../core/useRpc.ts";
import { readJellyStyle } from "./jellyLook.ts";
import { desktopJelly } from "./useJellyLook.ts";

export function useDesktopJellySync() {
  const { demo } = useConnection();
  const { data } = useRpc<{ jellyfishStyle?: unknown }>("appearance.get", undefined, ["appearance.changed"]);
  useEffect(() => {
    if (data && !demo) void desktopJelly.set(readJellyStyle(data.jellyfishStyle));
  }, [data, demo]);
}
