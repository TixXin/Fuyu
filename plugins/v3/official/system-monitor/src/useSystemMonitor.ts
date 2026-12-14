import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useId, useState, useSyncExternalStore } from "react";
import {
  DEFAULT_CONFIG,
  METHODS,
  TOPICS,
  featuresFor,
  type MonitorConfig,
  type MonitorState,
} from "./protocol.ts";
import { currentLocale, onLocaleChange } from "./locale.ts";

const initialState = (): MonitorState => ({
  config: { ...DEFAULT_CONFIG, locale: currentLocale() },
  platform: "other",
  features: featuresFor("other"),
  sample: null,
  sampling: false,
  updatedAt: 0,
});

function errorText(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

export type WatchMode = "page" | "bar" | "once";

export function useSystemMonitor(host: Context["host"], watch: boolean | WatchMode = false) {
  const mode: WatchMode = watch === true ? "page" : watch === false ? "once" : watch;
  const locale = useSyncExternalStore(onLocaleChange, currentLocale);
  const viewerId = useId();
  const [state, setState] = useState<MonitorState>(initialState);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const take = (next: MonitorState) => {
      setState((prev) => (next.updatedAt >= prev.updatedAt ? next : prev));
    };
    const off = host.on(TOPICS.state, take);
    if (mode === "page" || mode === "bar") {
      const method = mode === "page" ? METHODS.watchPage : METHODS.watchBar;
      host
        .call<MonitorState>(method, { viewerId, active: true, locale: currentLocale() })
        .then(take, (reason: unknown) => setError(errorText(reason)));
    } else {
      host
        .call<MonitorState>(METHODS.getState, { locale: currentLocale() })
        .then(take, (reason: unknown) => setError(errorText(reason)));
    }
    return () => {
      void off();
      if (mode === "page" || mode === "bar") {
        const method = mode === "page" ? METHODS.watchPage : METHODS.watchBar;
        void host.call(method, { viewerId, active: false }).catch(() => {});
      }
    };
  }, [host, viewerId, mode]);

  const updateConfig = useCallback(
    (patch: Partial<MonitorConfig>) => {
      setError(null);
      return host
        .call<MonitorState>(METHODS.setConfig, { ...patch, locale: currentLocale() })
        .then((next) => {
          setState(next);
          return next;
        })
        .catch((reason: unknown) => {
          setError(errorText(reason));
          return null;
        });
    },
    [host],
  );

  const refresh = useCallback(() => {
    setError(null);
    host
      .call<MonitorState>(METHODS.refresh, { locale: currentLocale() })
      .then(setState)
      .catch((reason: unknown) => setError(errorText(reason)));
  }, [host]);

  return { state, locale, error, updateConfig, refresh };
}
