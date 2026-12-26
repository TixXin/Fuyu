import type { ComputerActResult, ComputerBounds, ComputerCapture, ComputerControlPermissionStatus, ComputerNode, ComputerSnapshot, ComputerWindow } from "@fuyu/plugin-services";
import { integer, text } from "./model.ts";
import { surfaceError, type BuiltinSurface, type SurfaceCaller } from "./surfaces.ts";

export const DESKTOP_OWNER = "builtin:desktop";
export const DESKTOP_SURFACE = "desktop";
export const DIRECT_CAPTURE_BYTES = 2 * 1024 * 1024;
export const RELAY_CAPTURE_BYTES = 120 * 1024;
export const MAX_NODES = 400;
const MAX_WINDOWS = 60;
const ACTIONS = ["press", "focus", "setValue"] as const;
const DIRECT_STEPS = [
  { maxWidth: 1600, quality: 70 },
  { maxWidth: 1280, quality: 60 },
];
const RELAY_STEPS = [
  { maxWidth: 960, quality: 50 },
  { maxWidth: 720, quality: 40 },
  { maxWidth: 480, quality: 35 },
];
const NOT_GRANTED = new Set(["forbidden", "permission-undeclared"]);
const NO_WINDOW = 0x7fffffff;
const SECRET_ROLE = /secure|password/i;

type Action = (typeof ACTIONS)[number];

export interface DesktopClient {
  permissions(): Promise<ComputerControlPermissionStatus>;
  listWindows(): Promise<{ windows: ComputerWindow[] }>;
  snapshot(params: { windowId: number; interactiveOnly?: boolean }): Promise<ComputerSnapshot>;
  act(params: { generationId: string; windowId: number; ref: string; action: Action; value?: string }): Promise<ComputerActResult>;
  captureWindow(params: { windowId: number; maxWidth?: number; quality?: number }): Promise<ComputerCapture>;
  stop(): Promise<{ stopped: boolean; until: number }>;
}

const codeOf = (error: unknown) => String((error as { code?: unknown })?.code);

function translate(error: unknown): Error {
  const code = codeOf(error);
  if (NOT_GRANTED.has(code)) return surfaceError("COMPUTER_NOT_GRANTED", "turn on desktop control for Phone remote in its plugin details on the computer");
  if (code === "NO_PERMISSION") return surfaceError("OS_NOT_ALLOWED", "Fuyu has no accessibility or screen recording permission on the computer");
  if (code === "not-ready" || code === "unsupported") return surfaceError("UNAVAILABLE", "this Fuyu has no desktop control");
  return error instanceof Error ? error : surfaceError("FAILED", String(error));
}

async function guarded<T>(run: () => Promise<T>): Promise<T> {
  try {
    return await run();
  } catch (error) {
    throw translate(error);
  }
}

export function captureLimit(link: string | null): number {
  return link === "relay" || link === null ? RELAY_CAPTURE_BYTES : DIRECT_CAPTURE_BYTES;
}

const bytesOf = (base64: string) => Math.floor((base64.length * 3) / 4) - (base64.endsWith("==") ? 2 : base64.endsWith("=") ? 1 : 0);

export function phoneWindows(windows: ComputerWindow[]) {
  const shown = windows.filter((item) => item.bounds.width >= 40 && item.bounds.height >= 40 && (item.title.trim() || item.appName.trim()));
  shown.sort((a, b) => Number(b.isFocused) - Number(a.isFocused));
  return {
    windows: shown.slice(0, MAX_WINDOWS).map((item) => ({
      windowId: item.windowId,
      app: item.appName.slice(0, 80),
      title: item.title.slice(0, 160),
      focused: item.isFocused,
      minimized: item.isMinimized,
      restricted: item.restricted,
      width: Math.round(item.bounds.width),
      height: Math.round(item.bounds.height),
    })),
  };
}

const share = (value: number) => Math.round(value * 10_000) / 10_000;

function boxOf(node: ComputerBounds, frame: ComputerBounds) {
  const left = Math.max(node.x, frame.x);
  const top = Math.max(node.y, frame.y);
  const right = Math.min(node.x + node.width, frame.x + frame.width);
  const bottom = Math.min(node.y + node.height, frame.y + frame.height);
  if (right - left < 2 || bottom - top < 2) return null;
  return { x: share((left - frame.x) / frame.width), y: share((top - frame.y) / frame.height), w: share((right - left) / frame.width), h: share((bottom - top) / frame.height) };
}

export function phoneSnapshot(snapshot: ComputerSnapshot, frame: ComputerBounds | null) {
  const nodes = snapshot.nodes.flatMap((node: ComputerNode) => {
    const actions = node.actions.filter((action): action is Action => (ACTIONS as readonly string[]).includes(action));
    if (!actions.length) return [];
    const box = frame && frame.width > 0 && frame.height > 0 ? boxOf(node.bounds, frame) : null;
    const value = node.value === undefined || SECRET_ROLE.test(node.role) ? undefined : node.value.slice(0, 200);
    return [{ ref: node.ref, role: node.role, name: node.name.slice(0, 120), ...(value === undefined ? {} : { value }), box, actions, enabled: node.enabled }];
  });
  return {
    generationId: snapshot.generationId,
    windowId: snapshot.windowId,
    takenAt: snapshot.takenAt,
    truncated: snapshot.truncated || nodes.length > MAX_NODES,
    nodes: nodes.slice(0, MAX_NODES),
  };
}

export function desktopSurface(computer: DesktopClient | null, now: () => number = Date.now): BuiltinSurface {
  let stoppedUntil = 0;
  const client = () => {
    if (!computer) throw surfaceError("UNAVAILABLE", "this Fuyu has no desktop control");
    return computer;
  };
  const windowOf = (params: Record<string, unknown>) => integer(params, "windowId", 1, Number.MAX_SAFE_INTEGER) as number;
  const canAct = async () => {
    const status = await client().permissions().catch(() => null);
    return Boolean(status?.controlDeclared && status.controlGranted);
  };

  const requireUnlocked = async () => {
    try {
      await client().snapshot({ windowId: NO_WINDOW, interactiveOnly: true });
    } catch (error) {
      if (codeOf(error) !== "WINDOW_GONE") throw translate(error);
    }
  };

  const capture = async (params: Record<string, unknown>, caller: SurfaceCaller) => {
    const windowId = windowOf(params);
    await requireUnlocked();
    const limit = captureLimit(caller.link);
    for (const step of caller.link === "relay" || caller.link === null ? RELAY_STEPS : DIRECT_STEPS) {
      const shot = await guarded(() => client().captureWindow({ windowId, ...step }));
      const bytes = bytesOf(shot.base64);
      if (bytes <= limit) return { windowId, mime: shot.mime, width: shot.width, height: shot.height, bytes, data: shot.base64, at: now() };
    }
    throw surfaceError("TOO_LARGE", `the window does not fit in ${limit} bytes on this connection`);
  };

  const windows = async () => {
    await requireUnlocked();
    return phoneWindows((await guarded(() => client().listWindows())).windows);
  };

  const snapshot = async (params: Record<string, unknown>) => {
    const windowId = windowOf(params);
    const [taken, listed] = await Promise.all([guarded(() => client().snapshot({ windowId, interactiveOnly: true })), guarded(() => client().listWindows())]);
    const frame = listed.windows.find((item) => item.windowId === windowId)?.bounds ?? null;
    return phoneSnapshot(taken, frame);
  };

  const act = async (params: Record<string, unknown>) => {
    const action = params.action as Action;
    if (!ACTIONS.includes(action)) throw surfaceError("BAD_PARAMS", `action must be one of ${ACTIONS.join(", ")}`);
    const value = action === "setValue" ? (text(params, "value", 4000) as string) : undefined;
    const request = { generationId: text(params, "generationId", 128) as string, windowId: windowOf(params), ref: text(params, "ref", 64) as string, action, ...(value === undefined ? {} : { value }) };
    if (stoppedUntil > now()) throw surfaceError("STOPPED", "desktop control is paused after an emergency stop");
    const result = await guarded(() => client().act(request));
    if (result.ok) return { ok: true, mode: result.mode ?? "background" };
    const code = result.errorCode ?? "FAILED";
    if (code !== "NO_PERMISSION") throw surfaceError(code, `the computer refused: ${code}`);
    if (await canAct()) throw surfaceError("STOPPED", "desktop control was stopped on the computer; try again in a moment");
    throw surfaceError("COMPUTER_NOT_GRANTED", "turn on desktop control for Phone remote in its plugin details on the computer");
  };

  const stop = async () => {
    const result = await guarded(() => client().stop());
    stoppedUntil = Math.max(stoppedUntil, result.until);
    return { stopped: result.stopped, stoppedMs: Math.max(0, stoppedUntil - now()) };
  };

  return {
    plugin: DESKTOP_OWNER,
    surface: DESKTOP_SURFACE,
    title: { "zh-CN": "桌面视图", en: "Desktop view" },
    card: null,
    events: [],
    methods: {
      status: { level: "control", bucket: "continuous", quiet: true, run: async () => ({ available: computer !== null, canAct: computer ? await canAct() : false, stoppedMs: Math.max(0, stoppedUntil - now()) }) },
      windows: { level: "control", bucket: "continuous", run: () => windows() },
      snapshot: { level: "control", bucket: "continuous", run: (params) => snapshot(params) },
      capture: { level: "control", bucket: "continuous", run: (params, caller) => capture(params, caller) },
      act: { level: "control", bucket: "discrete", run: (params) => act(params) },
      stop: { level: "control", bucket: "continuous", run: () => stop() },
    },
  };
}
