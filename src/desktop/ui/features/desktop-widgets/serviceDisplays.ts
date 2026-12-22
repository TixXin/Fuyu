import { DESKTOP_CANVAS_MARGIN } from "./constants.ts";
import { matchMonitorKey } from "./monitorMatch.ts";

export type HostDisplayRecord = {
  id: string;
  monitorKey: string;
  name: string | null;
  primary: boolean;
  bounds: { x: number; y: number; width: number; height: number };
  workArea: { x: number; y: number; width: number; height: number };
  scaleFactor: number;
  logicalWorkWidth: number;
  logicalWorkHeight: number;
};

export type PublicDesktopDisplay = {
  id: string;
  name: string | null;
  primary: boolean;
  bounds: { x: number; y: number; width: number; height: number };
  workArea: { x: number; y: number; width: number; height: number };
  scaleFactor: number;
};

export type ResolvedDisplay = {
  displayId: string;
  monitorKey: string | null;
  canvasWidth: number;
  canvasHeight: number;
};

export function logicError(code: string, message: string, data?: Record<string, unknown>): Error {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export function fitsDesktopCanvas(width: number, height: number, canvasWidth: number, canvasHeight: number): boolean {
  return (
    width + DESKTOP_CANVAS_MARGIN * 2 <= canvasWidth &&
    height + DESKTOP_CANVAS_MARGIN * 2 <= canvasHeight
  );
}

export function desiredOriginForAnchor(
  anchor: string,
  width: number,
  height: number,
  canvasWidth: number,
  canvasHeight: number,
): { x: number; y: number } {
  const rightX = Math.max(DESKTOP_CANVAS_MARGIN, canvasWidth - width - 32);
  const bottomY = Math.max(DESKTOP_CANVAS_MARGIN, canvasHeight - height - 32);
  switch (anchor) {
    case "top-left":
      return { x: DESKTOP_CANVAS_MARGIN, y: 32 };
    case "bottom-left":
      return { x: DESKTOP_CANVAS_MARGIN, y: bottomY };
    case "bottom-right":
      return { x: rightX, y: bottomY };
    case "center":
      return { x: (canvasWidth - width) / 2, y: (canvasHeight - height) / 2 };
    default:
      return { x: rightX, y: 32 };
  }
}

export function toPublicDisplays(displays: readonly HostDisplayRecord[]): PublicDesktopDisplay[] {
  return displays.map((d) => ({
    id: d.id,
    name: d.name ?? null,
    primary: Boolean(d.primary),
    bounds: { ...d.bounds },
    workArea: { ...d.workArea },
    scaleFactor: d.scaleFactor,
  }));
}

export function resolveDisplayByMonitorKey(
  itemMonitorKey: string | null | undefined,
  fallbackMonitorKey: string | null,
  displays: readonly HostDisplayRecord[],
): ResolvedDisplay {
  const preferred = itemMonitorKey ?? fallbackMonitorKey;
  if (displays.length === 0) {
    return {
      displayId: preferred ?? "primary",
      monitorKey: preferred ?? null,
      canvasWidth: 1280,
      canvasHeight: 800,
    };
  }
  const matched = matchMonitorKey(preferred, displays.map((d) => d.monitorKey));
  const found =
    (matched ? displays.find((d) => d.monitorKey === matched) : undefined) ??
    displays.find((d) => d.primary) ??
    displays[0];
  return {
    displayId: found.id,
    monitorKey: found.monitorKey,
    canvasWidth: found.logicalWorkWidth > 0 ? found.logicalWorkWidth : 1280,
    canvasHeight: found.logicalWorkHeight > 0 ? found.logicalWorkHeight : 800,
  };
}

export function resolveRequestedDisplay(
  requestedDisplayId: string | undefined,
  fallbackMonitorKey: string | null,
  displays: readonly HostDisplayRecord[],
  maskDisplayId?: (rawDisplayId: string) => string,
): ResolvedDisplay {
  if (requestedDisplayId === undefined) {
    return resolveDisplayByMonitorKey(undefined, fallbackMonitorKey, displays);
  }
  const trimmed = requestedDisplayId.trim();
  if (!trimmed) throw logicError("bad-params", "display must be a non-empty display id");
  if (displays.length === 0) {
    if (trimmed === "primary") {
      return { displayId: "primary", monitorKey: fallbackMonitorKey, canvasWidth: 1280, canvasHeight: 800 };
    }
    throw logicError("bad-params", `unknown display "${trimmed}"`, { display: trimmed });
  }
  const found = displays.find(
    (d) => d.id === trimmed || (maskDisplayId !== undefined && maskDisplayId(d.id) === trimmed),
  );
  if (!found) throw logicError("bad-params", `unknown display "${trimmed}"`, { display: trimmed });
  return {
    displayId: found.id,
    monitorKey: found.monitorKey,
    canvasWidth: found.logicalWorkWidth > 0 ? found.logicalWorkWidth : 1280,
    canvasHeight: found.logicalWorkHeight > 0 ? found.logicalWorkHeight : 800,
  };
}
