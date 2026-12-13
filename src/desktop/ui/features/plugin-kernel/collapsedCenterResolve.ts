import type { SlotEntry, SlotWidth } from "./slots.ts";
import { safeExternalCheck } from "./externalSlotProps.ts";

export const DEFAULT_COLLAPSED_CENTER_SIZE = 22;

export interface ExternalCollapsedCenterProps {
  readonly paused: boolean;
  readonly size: number;
}

export interface ExternalCollapsedCenterMeta {
  width?: SlotWidth<ExternalCollapsedCenterProps>;
  shown?: (context: ExternalCollapsedCenterProps) => boolean;
}

export interface ResolvedExternalCollapsedCenter<T> {
  entry: T;
  props: ExternalCollapsedCenterProps;
  width: number;
}

function readExternalWidth(
  width: SlotWidth<ExternalCollapsedCenterProps> | undefined,
  props: ExternalCollapsedCenterProps,
): number {
  try {
    const raw = typeof width === "function" ? width(props) : width;
    return typeof raw === "number" && Number.isFinite(raw) && raw > 0 ? Math.round(raw) : 0;
  } catch {
    return 0;
  }
}

export function resolveExternalCollapsedCenter<
  T extends Pick<SlotEntry<ExternalCollapsedCenterProps, ExternalCollapsedCenterMeta>, "id" | "external" | "width" | "shown">,
>(
  entries: readonly T[],
  { paused, size = DEFAULT_COLLAPSED_CENTER_SIZE }: { paused: boolean; size?: number },
): ResolvedExternalCollapsedCenter<T> | null {
  const entry = entries[0];
  if (!entry || !entry.external) return null;
  const props: ExternalCollapsedCenterProps = { paused, size };
  if (!safeExternalCheck(entry.shown, props, true)) return null;
  return {
    entry,
    props,
    width: readExternalWidth(entry.width, props),
  };
}
