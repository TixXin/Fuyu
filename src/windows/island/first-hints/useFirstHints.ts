import { useCallback, useEffect, useRef, useState } from "react";
import { FIRST_HINTS } from "./catalog.ts";
import { dueHints, markFirstHintDismissed, markFirstHintShown, markIslandOpened, nextFirstHint, setFirstHintsOff, type HintContext, type HintSignal, type HintSpec } from "./hints.ts";
import { loadFirstHints, saveFirstHints } from "./storage.ts";

const SHOW_MS = 8000;

export type FirstHintTriggers = { signals: readonly HintSignal[]; opened: boolean; context: HintContext };

export function useFirstHints({ signals, opened, context }: FirstHintTriggers, { canShow, paused }: { canShow: boolean; paused: boolean }) {
  const [fired, setFired] = useState<ReadonlySet<HintSignal>>(() => new Set());
  const [current, setCurrent] = useState<HintSpec | null>(null);
  const [held, setHeld] = useState(false);
  const contextRef = useRef(context);
  useEffect(() => {
    contextRef.current = context;
  });

  const signalKey = signals.join(",");
  useEffect(() => {
    if (paused || signalKey === "") return;
    setFired((before) => {
      const added = signalKey.split(",").filter((signal) => !before.has(signal as HintSignal)) as HintSignal[];
      return added.length === 0 ? before : new Set([...before, ...added]);
    });
  }, [paused, signalKey]);

  useEffect(() => {
    if (opened && !paused) saveFirstHints(markIslandOpened(loadFirstHints()));
  }, [opened, paused]);

  useEffect(() => {
    if (current || !canShow || paused) return;
    const now = Date.now();
    const state = loadFirstHints();
    const spec = nextFirstHint(state, dueHints(FIRST_HINTS, fired, state, contextRef.current), now);
    if (!spec) return;
    saveFirstHints(markFirstHintShown(state, spec.id, now));
    setHeld(false);
    setCurrent(spec);
  }, [canShow, current, fired, paused]);

  useEffect(() => {
    if (current && (!canShow || paused)) setCurrent(null);
  }, [canShow, current, paused]);

  useEffect(() => {
    if (!current || held) return;
    const timer = window.setTimeout(() => setCurrent(null), SHOW_MS);
    return () => window.clearTimeout(timer);
  }, [current, held]);

  const dismiss = useCallback(() => {
    if (!current) return;
    saveFirstHints(markFirstHintDismissed(loadFirstHints(), current.id));
    setCurrent(null);
  }, [current]);

  const turnOff = useCallback(() => {
    saveFirstHints(setFirstHintsOff(loadFirstHints(), true));
    setCurrent(null);
  }, []);

  const hold = useCallback(() => setHeld(true), []);
  const release = useCallback(() => setHeld(false), []);

  return { current, dismiss, turnOff, hold, release };
}

export type FirstHintsController = ReturnType<typeof useFirstHints>;
