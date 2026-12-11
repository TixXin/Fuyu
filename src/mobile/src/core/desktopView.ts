export type DesktopAction = "press" | "focus" | "setValue";
export type DesktopWindow = { windowId: number; app: string; title: string; focused: boolean; minimized: boolean; restricted: boolean; width: number; height: number };
export type Box = { x: number; y: number; w: number; h: number };
export type DesktopNode = { ref: string; role: string; name: string; value?: string; box: Box | null; actions: DesktopAction[]; enabled: boolean };
export type DesktopSnapshot = { generationId: string; windowId: number; takenAt: number; truncated: boolean; nodes: DesktopNode[] };
export type DesktopShot = { windowId: number; uri: string; width: number; height: number; bytes: number; at: number };
export type DesktopStatus = { available: boolean; canAct: boolean; stoppedUntil: number };
export type Tier = "control" | "view" | "locked" | "stopped" | "off";

export type DesktopErrorKey =
  | "dvStale"
  | "dvLocked"
  | "dvRestricted"
  | "dvGone"
  | "dvNoControl"
  | "dvOsBlocked"
  | "dvStopped"
  | "dvTooLarge"
  | "dvUnsupported"
  | "dvUnavailable"
  | "dvNotGranted"
  | "dvBusy"
  | "dvFailed";

const ACTIONS: DesktopAction[] = ["press", "focus", "setValue"];
const MIMES = new Set(["image/jpeg", "image/webp", "image/png"]);
const ERRORS: Record<string, DesktopErrorKey> = {
  STALE_REF: "dvStale",
  SCREEN_LOCKED: "dvLocked",
  RESTRICTED_APP: "dvRestricted",
  WINDOW_GONE: "dvGone",
  COMPUTER_NOT_GRANTED: "dvNoControl",
  OS_NOT_ALLOWED: "dvOsBlocked",
  STOPPED: "dvStopped",
  TOO_LARGE: "dvTooLarge",
  UNSUPPORTED: "dvUnsupported",
  UNAVAILABLE: "dvUnavailable",
  NOT_GRANTED: "dvNotGranted",
  RATE_LIMITED: "dvBusy",
};

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const words = (value: unknown, max: number) => (typeof value === "string" ? value.slice(0, max) : "");
const count = (value: unknown) => (typeof value === "number" && Number.isFinite(value) ? value : 0);
const share = (value: unknown) => (typeof value === "number" && Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : null);

export function readWindows(value: unknown): DesktopWindow[] {
  const list = isObject(value) && Array.isArray(value.windows) ? value.windows : [];
  return list.flatMap((item): DesktopWindow[] => {
    if (!isObject(item) || !Number.isSafeInteger(item.windowId)) return [];
    return [{
      windowId: item.windowId as number,
      app: words(item.app, 80),
      title: words(item.title, 160),
      focused: item.focused === true,
      minimized: item.minimized === true,
      restricted: item.restricted === true,
      width: count(item.width),
      height: count(item.height),
    }];
  });
}

function readBox(value: unknown): Box | null {
  if (!isObject(value)) return null;
  const [x, y, w, h] = [share(value.x), share(value.y), share(value.w), share(value.h)];
  return x === null || y === null || w === null || h === null || w <= 0 || h <= 0 ? null : { x, y, w, h };
}

export function readSnapshot(value: unknown): DesktopSnapshot | null {
  if (!isObject(value) || typeof value.generationId !== "string" || !value.generationId || !Number.isSafeInteger(value.windowId)) return null;
  const list = Array.isArray(value.nodes) ? value.nodes : [];
  const nodes = list.flatMap((item): DesktopNode[] => {
    if (!isObject(item) || typeof item.ref !== "string" || !item.ref) return [];
    const actions = Array.isArray(item.actions) ? ACTIONS.filter((action) => (item.actions as unknown[]).includes(action)) : [];
    if (!actions.length) return [];
    const node: DesktopNode = { ref: item.ref, role: words(item.role, 40), name: words(item.name, 120), box: readBox(item.box), actions, enabled: item.enabled !== false };
    return [typeof item.value === "string" ? { ...node, value: item.value.slice(0, 200) } : node];
  });
  return { generationId: value.generationId, windowId: value.windowId as number, takenAt: count(value.takenAt), truncated: value.truncated === true, nodes };
}

export function readShot(value: unknown): DesktopShot | null {
  if (!isObject(value) || typeof value.data !== "string" || !value.data || !MIMES.has(value.mime as string) || !Number.isSafeInteger(value.windowId)) return null;
  const width = count(value.width);
  const height = count(value.height);
  if (width <= 0 || height <= 0) return null;
  return { windowId: value.windowId as number, uri: `data:${value.mime as string};base64,${value.data}`, width, height, bytes: count(value.bytes), at: count(value.at) };
}

const deadline = (ms: number, now: number) => (ms > 0 ? now + ms : 0);

export function readStatus(value: unknown, now = Date.now()): DesktopStatus {
  if (!isObject(value)) return { available: false, canAct: false, stoppedUntil: 0 };
  return { available: value.available !== false, canAct: value.canAct === true, stoppedUntil: deadline(count(value.stoppedMs), now) };
}

export function readStop(value: unknown, now = Date.now()): number {
  return isObject(value) ? deadline(count(value.stoppedMs), now) : 0;
}

export function tierOf(status: DesktopStatus | null, lastError: string | null, now: number): Tier {
  if (!status || !status.available) return "off";
  if (lastError === "SCREEN_LOCKED") return "locked";
  if (status.stoppedUntil > now) return "stopped";
  return status.canAct ? "control" : "view";
}

export function desktopErrorKey(code: string): DesktopErrorKey {
  return ERRORS[code] ?? "dvFailed";
}

export function nodeAt(nodes: DesktopNode[], x: number, y: number): DesktopNode | null {
  const hits = nodes.filter((node) => node.box && x >= node.box.x && x <= node.box.x + node.box.w && y >= node.box.y && y <= node.box.y + node.box.h);
  hits.sort((a, b) => (a.box as Box).w * (a.box as Box).h - (b.box as Box).w * (b.box as Box).h || Number(b.enabled) - Number(a.enabled));
  return hits[0] ?? null;
}

export function nodeLabel(node: DesktopNode): string {
  return node.name.trim() || node.value?.trim() || node.role;
}

export function mainAction(node: DesktopNode): DesktopAction | null {
  if (node.actions.includes("press")) return "press";
  if (node.actions.includes("setValue")) return "setValue";
  return node.actions.includes("focus") ? "focus" : null;
}

export function windowName(window: DesktopWindow): string {
  return window.title.trim() || window.app;
}
