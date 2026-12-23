import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useRef, useState } from "react";
import { EMPTY_RATES, METHODS, TOPICS, adoptSaved, defaultPrefs, mergePrefs, type CalculatorSettings, type Prefs, type RatesSnapshot } from "./model.ts";

export interface PrefsApi {
  prefs: Prefs;
  error: string | null;
  update: (patch: Partial<Prefs>) => void;
  field: (key: string, fallback?: string) => string;
  setField: (key: string, value: string) => void;
  setSettings: (patch: Partial<CalculatorSettings>) => void;
}

const errorText = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function usePrefs(ctx: Context): PrefsApi {
  const [prefs, setPrefs] = useState<Prefs>(defaultPrefs);
  const [error, setError] = useState<string | null>(null);
  const latest = useRef(0);

  useEffect(() => {
    let alive = true;
    const off = ctx.host.on(TOPICS.settings, (settings: CalculatorSettings) => setPrefs((current) => ({ ...current, settings })));
    const offPrefs = ctx.host.on(TOPICS.prefs, (saved: Prefs) => setPrefs((current) => adoptSaved(current, saved)));
    ctx.host.call<Prefs>(METHODS.prefs).then(
      (next) => {
        if (alive) setPrefs(next);
      },
      () => {},
    );
    return () => {
      alive = false;
      void off();
      void offPrefs();
    };
  }, [ctx]);

  const undo = useCallback(
    (before: Prefs, reason: unknown) => {
      setError(errorText(reason));
      ctx.host.call<Prefs>(METHODS.prefs).then(
        (saved) => setPrefs((current) => adoptSaved(current, saved)),
        () => setPrefs(before),
      );
    },
    [ctx],
  );

  const update = useCallback(
    (patch: Partial<Prefs>) => {
      const before = prefs;
      const turn = ++latest.current;
      setError(null);
      setPrefs((current) => mergePrefs(current, patch));
      ctx.host.call<Prefs>(METHODS.setPrefs, patch).then(
        (saved) => {
          if (turn === latest.current) setPrefs((current) => adoptSaved(current, saved));
        },
        (reason: unknown) => {
          if (turn === latest.current) undo(before, reason);
          else setError(errorText(reason));
        },
      );
    },
    [ctx, prefs, undo],
  );

  const field = useCallback((key: string, fallback = "") => prefs.fields[key] ?? fallback, [prefs]);
  const setField = useCallback((key: string, value: string) => update({ fields: { [key]: value } }), [update]);

  const setSettings = useCallback(
    (patch: Partial<CalculatorSettings>) => {
      const before = prefs;
      setError(null);
      setPrefs((current) => mergePrefs(current, { settings: patch }));
      ctx.host.call<Prefs>(METHODS.setSettings, patch).then(
        (saved) => setPrefs((current) => ({ ...current, settings: saved.settings })),
        (reason: unknown) => undo(before, reason),
      );
    },
    [ctx, prefs, undo],
  );

  return { prefs, error, update, field, setField, setSettings };
}

export function useRates(host: Context["host"], enabled = true) {
  const [rates, setRates] = useState<RatesSnapshot>(EMPTY_RATES);

  useEffect(() => {
    if (!enabled) return;
    const off = host.on(TOPICS.rates, (next: RatesSnapshot) => setRates(next));
    host.call<RatesSnapshot>(METHODS.rates).then(setRates, () => {});
    return () => {
      void off();
    };
  }, [host, enabled]);

  const refresh = useCallback(() => {
    host.call<RatesSnapshot>(METHODS.refreshRates).then(setRates, () => {});
  }, [host]);

  return { rates, refresh };
}
