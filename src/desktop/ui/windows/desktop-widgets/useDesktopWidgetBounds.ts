import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  createBoundsRateLimiter,
  DESKTOP_BOUNDS_PERMISSION,
  initialDesktopRect,
  resolveDesktopBoundsRequest,
  type DesktopBoundsPatch,
  type DesktopBoundsResult,
} from "../../features/desktop-widgets/bounds";
import { updateDesktopWidgetPosition, updateDesktopWidgetRect } from "../../features/desktop-widgets/layout";
import type { DesktopWidgetItem, DesktopWidgetRect, DesktopWidgetsSettings } from "../../features/desktop-widgets/types";
import type { DesktopWidgetSlotMeta } from "../../features/plugin-kernel/slots";

type BoundsMeta = DesktopWidgetSlotMeta & { external?: boolean; permissions?: readonly string[] };

export type BoundsCard = {
  id: string;
  item: DesktopWidgetItem;
  entry: { slot: "desktop" | "desktop-island" | "island"; desktopMeta?: BoundsMeta } | null;
  rect: DesktopWidgetRect;
};

type Viewport = { width: number; height: number };
type Save = (updater: (prev: DesktopWidgetsSettings) => DesktopWidgetsSettings) => DesktopWidgetsSettings;

function othersThan(layout: ReadonlyMap<string, DesktopWidgetRect>, id: string): DesktopWidgetRect[] {
  return [...layout].filter(([otherId]) => otherId !== id).map(([, rect]) => rect);
}

function placeFresh(prev: DesktopWidgetsSettings, fresh: readonly BoundsCard[], layout: ReadonlyMap<string, DesktopWidgetRect>, viewport: Viewport) {
  const placed = new Map(layout);
  const updates = new Map<string, Partial<DesktopWidgetItem>>();
  for (const card of fresh) {
    const meta = card.entry?.desktopMeta;
    if (!meta?.defaultDimensions && !meta?.defaultAnchor) continue;
    const rect = initialDesktopRect({
      current: placed.get(card.id) ?? card.rect,
      defaultDimensions: meta.defaultDimensions,
      defaultAnchor: meta.defaultAnchor,
      bounds: meta.resizable,
      others: othersThan(placed, card.id),
      canvas: viewport,
    });
    placed.set(card.id, rect);
    updates.set(card.id, { x: rect.x, y: rect.y, ...(meta.defaultDimensions ? { width: rect.width, height: rect.height } : {}) });
  }
  const ids = new Set(fresh.map((card) => card.id));
  return {
    ...prev,
    widgets: prev.widgets.map((item) => {
      if (!ids.has(item.id)) return item;
      const { fresh: _fresh, ...rest } = item;
      return { ...rest, ...updates.get(item.id) };
    }),
  };
}

export function useDesktopWidgetBounds({
  cards,
  layout,
  locked,
  viewport,
  save,
}: {
  cards: readonly BoundsCard[];
  layout: ReadonlyMap<string, DesktopWidgetRect>;
  locked: boolean;
  viewport: Viewport;
  save: Save;
}) {
  const [limiter] = useState(() => createBoundsRateLimiter());
  const latest = useRef({ cards, layout, locked, viewport, save });
  useLayoutEffect(() => {
    latest.current = { cards, layout, locked, viewport, save };
  }, [cards, layout, locked, save, viewport]);

  useEffect(() => {
    const fresh = cards.filter((card) => card.item.fresh && card.entry);
    if (fresh.length > 0) save((prev) => placeFresh(prev, fresh, layout, viewport));
  }, [cards, layout, save, viewport]);

  const request = useCallback(
    (id: string, patch: DesktopBoundsPatch): DesktopBoundsResult => {
      const state = latest.current;
      const card = state.cards.find((candidate) => candidate.id === id);
      const current = state.layout.get(id) ?? card?.rect ?? { x: 0, y: 0, width: 0, height: 0 };
      if (!card) return { applied: false, reason: "overlap-rejected", rect: current };
      const meta = card.entry?.desktopMeta;
      const permitted = card.entry?.slot === "desktop"
        && (meta?.external !== true || (meta.permissions ?? []).includes(DESKTOP_BOUNDS_PERMISSION));
      const result = resolveDesktopBoundsRequest({
        current,
        patch,
        others: othersThan(state.layout, id),
        canvas: state.viewport,
        bounds: meta?.resizable ?? null,
        permitted,
        locked: state.locked,
        allowed: () => limiter.take(id, Date.now()),
      });
      if (!result.applied) return result;
      const { width, height } = state.viewport;
      const resized = result.rect.width !== current.width || result.rect.height !== current.height;
      state.save((prev) =>
        resized
          ? updateDesktopWidgetRect(prev, id, result.rect, width, height, meta?.resizable)
          : updateDesktopWidgetPosition(prev, id, result.rect.x, result.rect.y, width, height),
      );
      return result;
    },
    [limiter],
  );

  const idsKey = cards.map((card) => card.id).join("\n");
  return useMemo(() => {
    const map = new Map<string, (patch: DesktopBoundsPatch) => DesktopBoundsResult>();
    for (const id of idsKey ? idsKey.split("\n") : []) map.set(id, (patch) => request(id, patch));
    return map;
  }, [idsKey, request]);
}
