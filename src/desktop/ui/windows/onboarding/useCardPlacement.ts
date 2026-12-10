import { useEffect, useRef, useState, type RefObject } from "react";
import type { IslandSpot, SafeInsets } from "./api";
import type { CardLayoutMode } from "./flow.ts";
import { islandEnvelope, rememberOpenIsland } from "./islandEnvelope.ts";
import { cardPlacement, type CardPlacement, type Viewport } from "./placement.ts";

const PRESS_HOLD_MS = 2000;
const RELEASE_HOLD_MS = 250;

type Snapshot = { key: string; placement: CardPlacement };

function useOpenIslandMemory(spot: IslandSpot | null): IslandSpot | null {
  const [seen, setSeen] = useState(spot);
  const [memory, setMemory] = useState(() => rememberOpenIsland(null, spot));
  if (seen !== spot) {
    setSeen(spot);
    setMemory(rememberOpenIsland(memory, spot));
  }
  return memory;
}

function usePressHold(card: RefObject<HTMLElement | null>, latest: RefObject<Snapshot | null>): Snapshot | null {
  const [held, setHeld] = useState<Snapshot | null>(null);

  useEffect(() => {
    let timer = 0;
    const releaseIn = (delay: number) => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setHeld(null), delay);
    };
    const down = (event: PointerEvent) => {
      if (!(event.target instanceof Node) || !card.current?.contains(event.target)) return;
      setHeld(latest.current);
      releaseIn(PRESS_HOLD_MS);
    };
    const up = () => releaseIn(RELEASE_HOLD_MS);
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("pointerup", up, true);
    window.addEventListener("pointercancel", up, true);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointerup", up, true);
      window.removeEventListener("pointercancel", up, true);
    };
  }, [card, latest]);

  return held;
}

export function useCardPlacement(
  card: RefObject<HTMLElement | null>,
  key: string,
  spot: IslandSpot | null,
  viewport: Viewport,
  layout: CardLayoutMode,
  workspace: boolean,
  insets: SafeInsets,
): CardPlacement {
  const memory = useOpenIslandMemory(spot);
  const live = cardPlacement(workspace ? islandEnvelope(spot, memory) : spot, viewport, layout, workspace, insets);
  const latest = useRef<Snapshot | null>(null);
  const held = usePressHold(card, latest);

  useEffect(() => {
    latest.current = { key, placement: live };
  });

  return held && held.key === key ? held.placement : live;
}
