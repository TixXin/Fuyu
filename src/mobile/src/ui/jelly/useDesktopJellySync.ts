import { useEffect } from "react";
import { useRpc } from "../../core/useRpc.ts";
import { readJellyStyle } from "./jellyLook.ts";
import { desktopJelly } from "./useJellyLook.ts";

export function useDesktopJellySync() {
  const { data } = useRpc<{ jellyfishStyle?: unknown }>("appearance.get", undefined, ["appearance.changed"]);
  useEffect(() => {
    if (data) void desktopJelly.set(readJellyStyle(data.jellyfishStyle));
  }, [data]);
}
