import { isTauri } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import {
  getActivePointerWatchers,
  listenActivePointerWatchersChanged,
  revokePluginPointerGrants,
  type ActivePointerWatcher,
} from "../../features/plugin-kernel/api";
import { useTranslation } from "../../i18n";

export type PointerMonitorNoticeController = {
  active: boolean;
  text: string | null;
  stopAll: () => void;
};

export function usePointerMonitorNotice(): PointerMonitorNoticeController {
  const copy = useTranslation().settings.pluginHost.pointerGrant;
  const [watchers, setWatchers] = useState<ActivePointerWatcher[]>([]);

  useEffect(() => {
    if (!isTauri) return;
    let live = true;
    let unlisten: (() => void) | undefined;
    void getActivePointerWatchers()
      .then((list) => {
        if (live && Array.isArray(list)) setWatchers(list);
      })
      .catch(() => undefined);
    void listenActivePointerWatchersChanged((list) => {
      if (live && Array.isArray(list)) setWatchers(list);
    })
      .then((stop) => {
        if (live) unlisten = stop;
        else stop();
      })
      .catch(() => undefined);
    return () => {
      live = false;
      unlisten?.();
    };
  }, []);

  const stopAll = useCallback(() => {
    const ids = watchers.map((item) => item.pluginId);
    setWatchers([]);
    for (const id of ids) {
      void revokePluginPointerGrants(id).catch(() => undefined);
    }
  }, [watchers]);

  const active = watchers.length > 0;
  const names = watchers.map((item) => item.pluginId).join(", ");
  return {
    active,
    text: active ? copy.islandActive(names) : null,
    stopAll,
  };
}
