import { useCallback, useEffect, useRef, useState } from "react";
import type { ActionCard } from "./runModel.ts";

const SHOWN_MS = { done: 9000, failed: 14000 } as const;

export function useActionCard() {
  const [card, setCard] = useState<ActionCard | null>(null);
  const timer = useRef(0);
  const current = useRef<ActionCard | null>(null);
  current.current = card;

  const dismiss = useCallback(() => {
    window.clearTimeout(timer.current);
    setCard(null);
  }, []);
  const release = useCallback(() => {
    window.clearTimeout(timer.current);
    const shown = current.current;
    if (shown) timer.current = window.setTimeout(() => setCard(null), SHOWN_MS[shown.kind]);
  }, []);
  const hold = useCallback(() => window.clearTimeout(timer.current), []);
  const show = useCallback((next: ActionCard) => {
    window.clearTimeout(timer.current);
    current.current = next;
    setCard(next);
    timer.current = window.setTimeout(() => setCard(null), SHOWN_MS[next.kind]);
  }, []);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  return { card, show, dismiss, hold, release };
}
