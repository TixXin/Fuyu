import { planCleanup } from "./cleanup.ts";
import { viewingParamFor, type ViewingTarget } from "./foregroundPolicy.ts";
import { notificationsActive } from "./notifyState.ts";
import type { PendingItem } from "./pendingWatch.ts";
import { kindsOf, livePrefsOf, mutedSessionsOf, switchesOf, type PrefsStore, type PushPrefs } from "./prefs.ts";
import type { Saved } from "../core/pushKeys.ts";
import type { RegStatus } from "./registrar.ts";
import type { Permission, PushSystem } from "./systemTypes.ts";

export const PREFS_VERSION_V2 = 2;
export const KEEP_SETTLE_MS = 500;

export type RpcLike = {
  request(method: string, params?: Record<string, unknown>): Promise<unknown>;
  on(event: string, listener: () => void): () => void;
};
export type ComputerLike = { id: string; state: string; epoch: number; name: string };
export type ConnectionLike = {
  subscribe(listener: () => void): () => void;
  computers(): ComputerLike[];
  rpcFor(id: string): RpcLike | null;
  isDemo?: () => boolean;
};
export type KeepAliveNative = { start(): void; stop(): void; running(): boolean };
export type AppLike = { state(): string; subscribe(listener: (state: string) => void): () => void };
export type LocalText = (language: "zh" | "en", computer: string, item: PendingItem) => { title: string; body: string };
export type LocalTextBuilder = LocalText;

export type ControllerDeps = {
  connection: ConnectionLike;
  system: PushSystem | null;
  prefs: PrefsStore;
  keepAlive: KeepAliveNative | null;
  app: AppLike;
  now: () => number;
  schedule: (run: () => void, ms: number) => () => void;
  localText: LocalText;
  liveSupported?: () => boolean;
  applyHideBody?: () => Promise<Saved>;
  onDismissAll?: () => void;
};

export type EnableResult = "ok" | "denied" | "unavailable";
export type PushState = {
  ready: boolean;
  supported: boolean;
  permission: Permission | "unknown";
  token: "unknown" | "ok" | "none";
  prefs: PushPrefs;
  statuses: Record<string, RegStatus>;
  keepAliveAvailable: boolean;
  keepAliveRunning: boolean;
};

export function sendPresence(options: {
  prefs: PushPrefs;
  permission: Permission | "unknown";
  viewing: ViewingTarget | null;
  desktopId: string;
  foreground: boolean;
  explicitClear?: boolean;
  rpc: (id: string, method: string, params?: Record<string, unknown>) => Promise<unknown>;
}): void {
  if (!notificationsActive(options.prefs, options.permission)) return;
  if (!options.foreground) {
    void options.rpc(options.desktopId, "push.presence", { foreground: false }).catch(() => undefined);
    return;
  }
  const active = viewingParamFor(options.viewing, options.desktopId);
  const params: Record<string, unknown> = active
    ? { foreground: true, viewing: active }
    : options.explicitClear
      ? { foreground: true, viewing: null }
      : { foreground: true };
  void options.rpc(options.desktopId, "push.presence", params).catch(() => undefined);
}

export function syncDesktopPrefs(options: {
  desktopId: string;
  prefs: PushPrefs;
  liveSupported: boolean;
  rpc: (id: string, method: string, params?: Record<string, unknown>) => Promise<unknown>;
}): Promise<unknown> {
  return options
    .rpc(options.desktopId, "push.setPrefs", {
      kinds: kindsOf(options.prefs, options.desktopId),
      mutedSessions: mutedSessionsOf(options.prefs, options.desktopId),
      live: { ...livePrefsOf(options.prefs, options.desktopId), supported: options.liveSupported },
      prefsVersion: PREFS_VERSION_V2,
    })
    .catch(() => undefined);
}

export async function runPresentedCleanup(options: {
  system: PushSystem | null;
  prefs: PushPrefs;
  permission: Permission | "unknown";
  appState: string;
  computers: { id: string; state: string }[];
  knownIds: (onlineIds: string[]) => Record<string, number[]>;
  viewing: ViewingTarget | null;
  onDismissAll?: () => void;
}): Promise<void> {
  if (!options.system || !notificationsActive(options.prefs, options.permission) || options.appState !== "active") {
    return;
  }
  const onlineIds = options.computers.filter((item) => item.state === "online").map((item) => item.id);
  const known = options.knownIds(onlineIds);
  const presented = await options.system.presented().catch(() => []);
  const plan = planCleanup(
    presented,
    { known, paired: options.computers.map((item) => item.id) },
    options.system.platform === "fcm",
    options.viewing,
  );
  if (plan.dismissAll) {
    await options.system.dismissAll().catch(() => undefined);
    options.onDismissAll?.();
  } else if (plan.dismiss.length) {
    await options.system.dismiss(plan.dismiss);
  }
  if (plan.badge !== null) {
    await options.system.setBadge(plan.badge);
  }
}

export function syncKeepAliveService(options: {
  native: { start(): void; stop(): void; running(): boolean } | null;
  want: boolean;
  appState: string;
  schedule: (run: () => void, ms: number) => () => void;
  emit: () => void;
}): void {
  const { native } = options;
  if (!native) return;
  if (!options.want && native.running()) {
    native.stop();
    options.schedule(options.emit, KEEP_SETTLE_MS);
  } else if (options.want && !native.running() && options.appState === "active") {
    native.start();
    options.schedule(options.emit, KEEP_SETTLE_MS);
  }
  options.emit();
}

export async function syncOnlineComputers(options: {
  isConfigured: () => boolean;
  statuses: () => Map<string, RegStatus>;
  onlineIds: () => string[];
  sync: (id: string, force: boolean) => Promise<void>;
  retryRejected: boolean;
}): Promise<void> {
  if (!options.isConfigured()) return;
  const map = options.statuses();
  const stale = new Set(["no-gateway", "failed"]);
  await Promise.all(
    options.onlineIds().map((id) => {
      const state = map.get(id)?.state;
      const force = state !== undefined && (stale.has(state) || (options.retryRejected && state === "rejected"));
      return options.sync(id, force);
    }),
  );
}

export async function notifyBackgroundApprovals(options: {
  desktopId: string;
  computerName: string;
  prefs: PushPrefs;
  added: readonly PendingItem[];
  system: PushSystem | null;
  localText: LocalTextBuilder;
}): Promise<void> {
  if (!options.system || !options.added.length || !switchesOf(options.prefs, options.desktopId).approval) return;
  for (const item of options.added) {
    const text = options.localText(options.system.language(), options.computerName, item);
    const data: Record<string, string> = {
      desktopId: options.desktopId,
      screen: "approval",
      approvalId: String(item.id),
    };
    if (item.agent && item.sessionId) {
      data.provider = item.agent;
      data.sessionId = item.sessionId;
    }
    await options.system.showLocal({ ...text, data }).catch(() => undefined);
  }
}

export function createHideBodySwitch({ prefs, applyHideBody }: Pick<ControllerDeps, "prefs" | "applyHideBody">): (on: boolean) => Promise<boolean> {
  let queue: Promise<unknown> = Promise.resolve();
  let last = 0;
  return (on) => {
    if (!applyHideBody) return Promise.resolve(false);
    const turn = ++last;
    const next = queue.then(async () => {
      if (turn !== last) return true;
      const before = (await prefs.load()).hideBody;
      await prefs.update({ hideBody: on });
      const { ok, hidden } = await applyHideBody();
      if (ok) return true;
      const actual = hidden ?? before;
      await prefs.update({ hideBody: actual });
      return turn !== last || actual === on;
    });
    queue = next.catch(() => undefined);
    return next;
  };
}
