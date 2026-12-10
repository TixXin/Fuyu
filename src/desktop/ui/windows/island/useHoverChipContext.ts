import { useEffect, useMemo, useRef, useState, type ComponentType } from "react";
import type { IslandHoverCardContribution } from "../../features/plugin-kernel/islandContributions";
import { localizedTitle } from "../../features/plugin-kernel/slotTitle";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import { useLocale, useTranslation } from "../../i18n";
import { matchHoverCardForChip, type PreviewCard } from "./hoverPreview";
import { pageSlot } from "./slots/pageSlot";
import type { IslandPage } from "./types";
import { useCollapsedItemNames } from "./useCollapsedItemNames";

export type HoverChipContextCard = PreviewCard & {
  customIcon?: ComponentType<{ size?: number | string; strokeWidth?: number | string }>;
};

const NEUTRAL_ITEMS = new Set(["status-light"]);

type HoveredUnit = {
  element: HTMLElement;
  items: string[];
  opensPage: string | null;
};

function readUnitTooltip(unit: HTMLElement): string | null {
  const candidates = [unit, ...Array.from(unit.querySelectorAll<HTMLElement>("[data-tooltip], [title], [aria-label]"))];
  for (const node of candidates) {
    const title = node.getAttribute("title");
    if (title !== null) {
      node.removeAttribute("title");
      if (title.trim()) node.dataset.tooltip = title.trim();
    }
    const tip = node.dataset.tooltip?.trim();
    if (tip) return tip;
  }
  for (const node of candidates) {
    const label = node.getAttribute("aria-label")?.trim();
    if (label && !/^[\d+]+$/.test(label)) return label;
  }
  return null;
}

export function useHoverChipContext({
  enabled,
  previewOpen,
  homePage,
  hoverCards,
}: {
  enabled: boolean;
  previewOpen: boolean;
  homePage: IslandPage;
  hoverCards: readonly IslandHoverCardContribution[];
}): HoverChipContextCard | null {
  const t = useTranslation();
  const { locale } = useLocale();
  const nameOf = useCollapsedItemNames();
  const pages = useSlotEntries(pageSlot);
  const [hoveredUnit, setHoveredUnit] = useState<HoveredUnit | null>(null);
  const [liveTooltip, setLiveTooltip] = useState<string | null>(null);
  const unitRef = useRef<HoveredUnit | null>(null);
  unitRef.current = hoveredUnit;

  useEffect(() => {
    if (!enabled) {
      setHoveredUnit(null);
      setLiveTooltip(null);
      return;
    }
    const onOver = (event: PointerEvent) => {
      const target = event.target instanceof Element ? event.target : null;
      if (!target) return;
      if (target.closest(".island-hover-preview")) return;
      if (!target.closest(".island__collapsed")) return;
      const unit = target.closest<HTMLElement>("[data-bar-unit]");
      if (!unit) {
        if (unitRef.current !== null) {
          setHoveredUnit(null);
          setLiveTooltip(null);
        }
        return;
      }
      const rawItems = unit.getAttribute("data-bar-items") ?? unit.getAttribute("data-bar-unit") ?? "";
      const items = rawItems.split(/\s+/).filter(Boolean);
      if (items.length === 0 || items.every((item) => NEUTRAL_ITEMS.has(item))) {
        if (unitRef.current !== null) {
          setHoveredUnit(null);
          setLiveTooltip(null);
        }
        return;
      }
      const opener = unit.querySelector<HTMLElement>("[data-opens-page]") ?? unit.closest<HTMLElement>("[data-opens-page]");
      const opensPage = opener?.getAttribute("data-opens-page") ?? null;
      setHoveredUnit((prev) => (prev?.element === unit ? prev : { element: unit, items, opensPage }));
      setLiveTooltip(readUnitTooltip(unit));
    };
    const onLeave = (event: PointerEvent) => {
      const target = event.target instanceof Element ? event.target : null;
      if (target?.classList.contains("island")) {
        setHoveredUnit(null);
        setLiveTooltip(null);
      }
    };
    document.addEventListener("pointerover", onOver, true);
    document.addEventListener("pointerleave", onLeave, true);
    return () => {
      document.removeEventListener("pointerover", onOver, true);
      document.removeEventListener("pointerleave", onLeave, true);
    };
  }, [enabled]);

  useEffect(() => {
    if (!previewOpen) {
      setHoveredUnit(null);
      setLiveTooltip(null);
    }
  }, [previewOpen]);

  useEffect(() => {
    if (!enabled || !previewOpen || !hoveredUnit) return;
    const sync = () => {
      if (!hoveredUnit.element.isConnected) {
        setHoveredUnit(null);
        setLiveTooltip(null);
        return;
      }
      setLiveTooltip(readUnitTooltip(hoveredUnit.element));
    };
    sync();
    const timer = window.setInterval(sync, 500);
    return () => window.clearInterval(timer);
  }, [enabled, hoveredUnit, previewOpen]);

  return useMemo(() => {
    if (!enabled || !hoveredUnit) return null;
    const matched = matchHoverCardForChip(hoverCards, hoveredUnit.items);
    if (matched) return matched;
    const primaryId = hoveredUnit.items[0];
    const pageEntry = pages.find(
      (entry) => entry.id === hoveredUnit.opensPage || entry.id === primaryId,
    );
    const displayName = localizedTitle(pageEntry?.title, locale) ?? nameOf(primaryId);
    const tip = liveTooltip?.trim() || "";
    if (!tip && !hoveredUnit.opensPage) return null;
    return {
      id: `chip:${primaryId}`,
      kind: "plugin",
      urgent: false,
      page: (hoveredUnit.opensPage as IslandPage | null) ?? homePage,
      title: tip || displayName,
      subtitle: tip && tip !== displayName ? displayName : t.island.hoverPreviewCard.open,
      contextual: true,
      customIcon: pageEntry?.icon,
    };
  }, [enabled, homePage, hoverCards, hoveredUnit, liveTooltip, locale, nameOf, pages, t]);
}
