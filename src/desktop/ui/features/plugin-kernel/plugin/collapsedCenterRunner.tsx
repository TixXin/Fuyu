import { useMemo } from "react";
import { usePageHidden } from "../../../lib/usePageHidden";
import {
  DEFAULT_COLLAPSED_CENTER_SIZE,
  resolveExternalCollapsedCenter,
  type ExternalCollapsedCenterMeta,
  type ExternalCollapsedCenterProps,
} from "../collapsedCenterResolve";
import { useProvideIslandDecor, type IslandDecor } from "../islandDecor";
import { defineSlot } from "../slots";
import { SlotView } from "../SlotView";
import { useSlotEntries } from "../useSlotEntries";

const centerSlot = defineSlot<ExternalCollapsedCenterProps, ExternalCollapsedCenterMeta>("island.collapsed-center/v1");
const EMPTY: IslandDecor = {};

type RunnerProps = {
  mode?: string;
  isTucked?: boolean;
  quiet?: boolean;
};

export function ExternalCollapsedCenterRunner({ mode, isTucked, quiet }: RunnerProps) {
  const hidden = usePageHidden();
  const paused = mode !== "collapsed" || Boolean(isTucked) || Boolean(quiet) || hidden;
  const entries = useSlotEntries(centerSlot);
  const resolved = useMemo(
    () => resolveExternalCollapsedCenter(entries, { paused, size: DEFAULT_COLLAPSED_CENTER_SIZE }),
    [entries, paused],
  );
  const decor = useMemo<IslandDecor>(() => {
    if (!resolved) return EMPTY;
    const { entry, props, width } = resolved;
    return {
      center: <SlotView slot={centerSlot} props={props} select={(all) => all.filter((item) => item.id === entry.id)} />,
      centerWidth: width,
    };
  }, [resolved]);
  useProvideIslandDecor("plugin-kernel.collapsed-center", decor);
  return null;
}
