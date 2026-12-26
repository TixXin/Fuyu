import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useState } from "react";
import { METHODS, TOPICS, type AlarmSnapshot } from "./model.ts";
import { DEFAULT_SETTINGS } from "./settingsModel.ts";

const EMPTY: AlarmSnapshot = { alarms: [], ringing: null, snoozed: null, settings: DEFAULT_SETTINGS, at: 0 };
const errorText = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function useAlarm(ctx: Context) {
  const [state, setState] = useState<AlarmSnapshot>(EMPTY);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let pushed = false;
    const off = ctx.host.on(TOPICS.snapshot, (next: AlarmSnapshot) => {
      pushed = true;
      setState(next);
    });
    ctx.host.call<AlarmSnapshot>(METHODS.snapshot).then(
      (next) => {
        if (!pushed) setState(next);
      },
      (reason: unknown) => setError(errorText(reason)),
    );
    return () => {
      void off();
    };
  }, [ctx]);

  const invoke = useCallback(
    async (method: string, params?: unknown): Promise<boolean> => {
      setError(null);
      try {
        setState(await ctx.host.call<AlarmSnapshot>(method, params));
        return true;
      } catch (reason) {
        setError(errorText(reason));
        return false;
      }
    },
    [ctx],
  );

  return { state, error, invoke };
}
