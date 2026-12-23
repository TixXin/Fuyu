import { sanitizeSlotProps, type SlotRegistry } from "@fuyu/plugin-base/client/slots";
import { slotPropsAllowlist } from "./slotPointsRegistry.ts";

const EMPTY_PROPS: Readonly<Record<never, never>> = Object.freeze({});
const COLLAPSED_PROPS = new Map<string, Readonly<{ paused?: boolean; visible?: boolean }>>();

function collapsedProps({ paused, visible }: Record<string, unknown>) {
  const props = { ...(typeof paused === "boolean" && { paused }), ...(typeof visible === "boolean" && { visible }) };
  const key = JSON.stringify(props);
  const known = COLLAPSED_PROPS.get(key) ?? Object.freeze(props);
  COLLAPSED_PROPS.set(key, known);
  return known;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

export function externalSlotProps(slot: string, props: unknown, registry?: SlotRegistry): unknown {
  const allowlist = slotPropsAllowlist(slot, registry);
  if (slot === "island.collapsed-center/v1") {
    const picked = sanitizeSlotProps(props, allowlist);
    return {
      paused: Boolean(picked.paused),
      size: typeof picked.size === "number" && Number.isFinite(picked.size) ? picked.size : 0,
    };
  }
  if (allowlist.length === 0 || !isRecord(props)) return EMPTY_PROPS;
  const filtered = sanitizeSlotProps(props, allowlist);
  if (slot === "island.header/v1") {
    return typeof filtered.page === "string" ? { page: filtered.page } : EMPTY_PROPS;
  }
  if (slot === "island.collapsed/v1") {
    return collapsedProps(filtered);
  }
  if (slot === "island.runner/v1") {
    return typeof filtered.quiet === "boolean" ? { quiet: filtered.quiet } : EMPTY_PROPS;
  }
  return Object.keys(filtered).length === 0 ? EMPTY_PROPS : filtered;
}

export function safeExternalCheck<T>(fn: ((context: T) => boolean) | undefined, context: T, fallback = true): boolean {
  if (typeof fn !== "function") return fallback;
  try {
    return Boolean(fn(context));
  } catch {
    return fallback;
  }
}

export function hasSlotComponent(value: unknown): boolean {
  return typeof value === "function" || (typeof value === "object" && value !== null);
}
