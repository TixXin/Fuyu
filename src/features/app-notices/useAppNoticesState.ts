import { isTauri } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { getAppNoticesState, listenAppNoticesChanged, openAppNoticesSettings, requestAppNoticesAccess, type AppNoticesState } from "./api";

const EMPTY: AppNoticesState = { status: "disabled", error: null, apps: [] };

function normalize(value: unknown): AppNoticesState {
  if (!value || typeof value !== "object") return EMPTY;
  const { status, error, apps } = value as Partial<AppNoticesState>;
  return {
    status: typeof status === "string" ? status : "disabled",
    error: error ?? null,
    apps: Array.isArray(apps) ? apps.filter((app) => app && typeof app.id === "string") : [],
  };
}

export function useAppNoticesState(enabled: boolean) {
  const [state, setState] = useState<AppNoticesState>(EMPTY);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!enabled || !isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listenAppNoticesChanged((next) => {
      if (!disposed) setState(normalize(next));
    }).then((off) => {
      if (disposed) off();
      else unlisten = off;
    });
    void getAppNoticesState()
      .then((next) => {
        if (!disposed) setState(normalize(next));
      })
      .catch((error: unknown) => console.error("Could not read the app notification state", error));
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [enabled]);

  const run = useCallback((action: () => Promise<unknown>) => {
    setBusy(true);
    void action()
      .catch((error: unknown) => console.error("App notification permission action failed", error))
      .finally(() => setBusy(false));
  }, []);

  const grant = useCallback(() => run(requestAppNoticesAccess), [run]);
  const openSettings = useCallback(() => run(() => openAppNoticesSettings(true)), [run]);

  return { state: enabled ? state : EMPTY, busy, grant, openSettings };
}
