import { useMemo } from "react";
import { useWindowOnScreen } from "../../lib/useWindowOnScreen";
import { isCollapsedItemHidden } from "../../lib/settings/collapsedItems";
import { useCollapsedPlacements } from "../../lib/settings/useCollapsedPlacements";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { externalSlotProps, safeExternalCheck } from "../../features/plugin-kernel/externalSlotProps";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import type { CollapsedSlots } from "./types";
import "./slots/builtins";
import { listenIslandHover } from "./api";
import { collapsedGaugeSlot, slotWidth, type CollapsedGaugeContext } from "./slots/collapsed";
import { CollapsedFit } from "./CollapsedFit";
import { collapsedFit, fitFloor } from "./collapsedFitStore";

const EMPTY: CollapsedSlots = {};

export function useCollapsedGauges(paused: boolean, shown = !paused): CollapsedSlots {
  const { hints } = useIslandContributed();
  const { placements } = useCollapsedPlacements();
  const onScreen = useWindowOnScreen();
  const still = paused || !onScreen;
  const visible = shown && onScreen;
  const entries = useSlotEntries(collapsedGaugeSlot);
  const gaugeContext = useMemo<CollapsedGaugeContext>(
    () => ({ paused: still, visible, hints, listenIslandHover }),
    [still, visible, hints],
  );
  const gauges = useMemo(
    () =>
      entries.filter((entry) => {
        if (entry.group !== "gauges") return false;
        if (entry.hideable && isCollapsedItemHidden(placements, entry.id)) return false;
        if (entry.external) {
          return safeExternalCheck(entry.shown, externalSlotProps("island.collapsed/v1", gaugeContext) as CollapsedGaugeContext);
        }
        return entry.shown?.(gaugeContext) ?? true;
      }),
    [entries, placements, gaugeContext],
  );
  return useMemo(() => {
    if (gauges.length === 0) return EMPTY;
    const externalContext = externalSlotProps("island.collapsed/v1", gaugeContext);
    const slots: CollapsedSlots = {
      gauges: gauges.map(({ id, external, width }) => {
        const view = <SlotView key={id} slot={collapsedGaugeSlot} props={gaugeContext} select={(items) => items.filter((item) => item.id === id)} />;
        return { id, node: external ? <CollapsedFit key={id} id={id} floor={fitFloor(width, externalContext)}>{view}</CollapsedFit> : view };
      }),
    };
    const sideWidth = gauges.reduce(
      (sum, entry) =>
        sum + (entry.external ? (collapsedFit.has(entry.id) ? 0 : fitFloor(entry.width, externalContext)) : slotWidth(entry.width, gaugeContext)),
      0,
    );
    if (sideWidth > 0) slots.sideWidth = sideWidth;
    return slots;
  }, [gauges, gaugeContext]);
}
