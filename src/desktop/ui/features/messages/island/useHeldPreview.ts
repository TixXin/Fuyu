import { useEffect, useState } from "react";
import type { IslandHost } from "../../plugin-kernel/islandHost";
import type { MessagePreview } from "../messagePreview";
import {
  EMPTY_HELD_PREVIEW_STATE,
  hoverHeldPreviewState,
  syncHeldPreviewState,
  touchHeldPreviewState,
  type HeldPreviewState,
} from "./heldPreview.ts";

export function useHeldPreview(preview: MessagePreview | null, active: boolean, host: IslandHost) {
  const [state, setState] = useState<HeldPreviewState>(EMPTY_HELD_PREVIEW_STATE);
  const live = active ? preview : null;
  const synced = syncHeldPreviewState(state, live, active, Date.now());
  if (synced !== state) setState(synced);

  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void host.listenHover((inside) => {
      setState((current) => hoverHeldPreviewState(current, inside, Date.now()));
    }).then((stop) => {
      if (cancelled) stop();
      else unlisten = stop;
    }).catch(() => undefined);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [active, host]);

  useEffect(() => {
    if (!active) return;
    const touch = () => {
      setState((current) => touchHeldPreviewState(current));
    };
    window.addEventListener("pointerdown", touch, true);
    return () => window.removeEventListener("pointerdown", touch, true);
  }, [active]);

  const deadline = synced.held?.deadline ?? null;
  useEffect(() => {
    if (deadline === null) return;
    const timer = window.setTimeout(() => {
      setState((current) => (current.held?.deadline === deadline ? { ...current, held: null } : current));
    }, Math.max(0, deadline - Date.now()));
    return () => window.clearTimeout(timer);
  }, [deadline]);

  return live ?? (active ? synced.held?.preview ?? null : null);
}
