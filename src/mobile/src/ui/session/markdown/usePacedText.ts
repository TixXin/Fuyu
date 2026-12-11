import { useEffect, useState } from "react";
import { useReducedMotion } from "../../useReducedMotion.ts";
import { nextCut, PACE_STEP_MS, paceChunk } from "./pace.ts";

const PLAYED_LIMIT = 200;
const played = new Set<string>();

function markPlayed(text: string): void {
  played.add(text);
  if (played.size > PLAYED_LIMIT) played.delete(played.values().next().value as string);
}

export function usePacedText(text: string, active: boolean): string {
  const reduced = useReducedMotion();
  const [paced] = useState(() => active && !played.has(text));
  const run = paced && !reduced;
  const [shown, setShown] = useState(run ? 0 : text.length);
  useEffect(() => {
    if (!run) return undefined;
    markPlayed(text);
    const chunk = paceChunk(text.length);
    const timer = setInterval(() => {
      setShown((current) => {
        const next = nextCut(text, current, chunk);
        if (next >= text.length) clearInterval(timer);
        return next;
      });
    }, PACE_STEP_MS);
    return () => clearInterval(timer);
  }, [text, run]);
  return run ? text.slice(0, shown) : text;
}
