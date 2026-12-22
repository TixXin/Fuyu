import { sameViewingTarget, type ViewingTarget } from "./foregroundPolicy.ts";
import { notificationsActive } from "./notifyState.ts";
import { createPendingWatch } from "./pendingWatch.ts";
import {
  allKinds,
  isSessionMutedInPrefs,
  kindsOf,
  livePrefsOf,
  mutedSessionsOf,
  withLivePrefs,
  withMutedSession,
  withoutMutedSessions,
  type LiveActivityLevel,
  type MutedSessionRef,
  type PushKindName,
} from "./prefs.ts";
import {
  createHideBodySwitch,
  notifyBackgroundApprovals,
  PREFS_VERSION_V2,
  runPresentedCleanup,
  sendPresence,
  syncDesktopPrefs,
  syncKeepAliveService,
  syncOnlineComputers,
  type ControllerDeps,
  type EnableResult,
  type PushState,
} from "./pushSync.ts";
import { createRegistrar } from "./registrar.ts";
import type { Permission } from "./systemTypes.ts";

export type { AppLike, ComputerLike, ConnectionLike, ControllerDeps, EnableResult, KeepAliveNative, LocalText, PushState, RpcLike } from "./pushSync.ts";

const UNREGISTER_WAIT_MS = 2500;
const RENEW_CHECK_MS = 6 * 60 * 60 * 1000;

export function createPushController(deps: ControllerDeps) {
  const { connection, system, prefs, app } = deps;
  const hideBodySwitch = createHideBodySwitch(deps);
  const listeners = new Set<() => void>();
  const epochs = new Map<string, number>();
  const offs = new Map<string, Array<() => void>>();
  let ready = false;
  let started = false;
  let permission: Permission | "unknown" = "unknown";
  let token: string | null = null;
  let tokenState: PushState["token"] = "unknown";
  let stopToken: (() => void) | null = null;
  let viewing: ViewingTarget | null = null;
  let snap: PushState;

  const isLiveSupported = () => (deps.liveSupported ? deps.liveSupported() : true);
  const online = (id: string) => connection.computers().some((item) => item.id === id && item.state === "online");
  const isDemo = () => connection.isDemo?.() === true;
  const onlineIds = () => connection.computers().filter((item) => item.state === "online").map((item) => item.id);
  const rpc = (id: string, method: string, params: Record<string, unknown> = {}) => {
    const client = connection.rpcFor(id);
    return client
      ? client.request(method, params)
      : Promise.reject(Object.assign(new Error("offline"), { code: "OFFLINE" }));
  };

  const registrar = createRegistrar({ now: deps.now, schedule: deps.schedule, online, request: rpc });
  const watch = createPendingWatch((id) => rpc(id, "approvals.list"));

  const keepAliveRunning = () => Boolean(deps.keepAlive?.running());
  const build = (): PushState => ({
    ready,
    supported: system !== null,
    permission,
    token: tokenState,
    prefs: prefs.get(),
    statuses: Object.fromEntries(registrar.statuses()),
    keepAliveAvailable: deps.keepAlive !== null,
    keepAliveRunning: keepAliveRunning(),
  });
  snap = build();
  const emit = () => {
    snap = build();
    for (const listener of listeners) listener();
  };
  registrar.subscribe(emit);
  prefs.subscribe(emit);

  function configure() {
    if (!system || !notificationsActive(prefs.get(), permission) || !token) return registrar.configure(null);
    registrar.configure({
      platform: system.platform,
      token,
      environment: system.environment,
      language: system.language(),
      kinds: (id) => kindsOf(prefs.get(), id),
      mutedSessions: (id) => mutedSessionsOf(prefs.get(), id),
      live: (id) => ({ ...livePrefsOf(prefs.get(), id), supported: isLiveSupported() }),
      prefsVersion: PREFS_VERSION_V2,
    });
  }

  function presence(id: string, foreground: boolean, explicitClear = false) {
    sendPresence({ prefs: prefs.get(), permission, viewing, desktopId: id, foreground, explicitClear, rpc });
  }

  function syncPrefs(desktopId: string) {
    if (isDemo() || !online(desktopId)) return Promise.resolve();
    return syncDesktopPrefs({ desktopId, prefs: prefs.get(), liveSupported: isLiveSupported(), rpc });
  }

  async function cleanup() {
    await runPresentedCleanup({
      system,
      prefs: prefs.get(),
      permission,
      appState: app.state(),
      computers: connection.computers(),
      knownIds: (ids) => watch.idsFor(ids),
      viewing,
      onDismissAll: deps.onDismissAll,
    });
  }

  async function refreshPending(id: string) {
    if (isDemo()) return;
    const current = prefs.get();
    if (!current.enabled && current.sawApproval && !current.keepAlive) return;
    const result = await watch.refresh(id);
    if (!result) return;
    const active = app.state() === "active";
    if (active && result.all.length && !prefs.get().sawApproval) void prefs.update({ sawApproval: true });
    if (!active && keepAliveRunning()) {
      const computerName = connection.computers().find((item) => item.id === id)?.name ?? "";
      await notifyBackgroundApprovals({
        desktopId: id,
        computerName,
        prefs: current,
        added: result.added,
        system,
        localText: deps.localText,
      });
    }
    if (active) await cleanup();
  }

  function attach(id: string) {
    for (const off of offs.get(id) ?? []) off();
    const client = connection.rpcFor(id);
    offs.set(
      id,
      client
        ? [
            client.on("approvals.arrived", () => void refreshPending(id)),
            client.on("approvals.closed", () => void refreshPending(id)),
          ]
        : [],
    );
  }

  function onConnected(id: string) {
    attach(id);
    presence(id, app.state() === "active");
    if (registrar.isConfigured()) {
      void registrar.sync(id, true);
    } else if (prefs.get().pendingUnregister.includes(id)) {
      void rpc(id, "push.unregister")
        .catch(() => undefined)
        .then(() =>
          prefs.update((current) => ({
            pendingUnregister: current.pendingUnregister.filter((item) => item !== id),
          })),
        );
    } else if (mutedSessionsOf(prefs.get(), id).length > 0) {
      void syncPrefs(id);
    }
    void refreshPending(id);
  }

  function syncKeepAlive() {
    syncKeepAliveService({
      native: deps.keepAlive,
      want: prefs.get().keepAlive && connection.computers().length > 0,
      appState: app.state(),
      schedule: deps.schedule,
      emit,
    });
  }

  function onConnection() {
    const computers = connection.computers();
    const live = new Set(computers.map((item) => item.id));
    for (const item of computers) {
      if (item.state === "online") {
        if (epochs.get(item.id) !== item.epoch) {
          epochs.set(item.id, item.epoch);
          onConnected(item.id);
        }
      } else {
        epochs.delete(item.id);
        if (registrar.isConfigured()) void registrar.sync(item.id);
      }
    }
    for (const id of [...offs.keys()]) {
      if (live.has(id)) continue;
      for (const off of offs.get(id) ?? []) off();
      offs.delete(id);
      epochs.delete(id);
      registrar.drop(id);
      watch.drop(id);
    }
    syncKeepAlive();
  }

  function syncOnline(retryRejected: boolean): Promise<void> {
    return syncOnlineComputers({
      isConfigured: () => registrar.isConfigured(),
      statuses: () => registrar.statuses(),
      onlineIds,
      sync: (id, force) => registrar.sync(id, force),
      retryRejected,
    });
  }

  function refreshAll() {
    for (const id of onlineIds()) {
      presence(id, true);
      void refreshPending(id);
    }
  }

  function onApp(state: string) {
    if (state === "active") {
      refreshAll();
      void syncOnline(false);
      syncKeepAlive();
    } else if (state === "background") {
      for (const id of onlineIds()) presence(id, false);
    }
  }

  async function activate(connectedNow: boolean) {
    if (!system) return;
    token = await system.token();
    tokenState = token ? "ok" : "none";
    stopToken?.();
    stopToken = token
      ? system.onToken((next) => {
          token = next;
          tokenState = "ok";
          configure();
          void registrar.syncAll(onlineIds(), true);
        })
      : null;
    configure();
    if (connectedNow) {
      refreshAll();
      void registrar.syncAll(onlineIds(), true);
    }
    emit();
  }

  const wait = (ms: number) => new Promise<void>((resolve) => void deps.schedule(resolve, ms));

  return {
    getState: () => snap,
    currentViewing: () => viewing,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    async start(): Promise<void> {
      if (started) return;
      started = true;
      await prefs.load();
      if (system) {
        permission = await system.permission().catch(() => "unknown" as const);
        if (prefs.get().enabled && permission !== "granted" && permission !== "undetermined") {
          await prefs.update({ enabled: false });
        }
        if (notificationsActive(prefs.get(), permission)) await activate(false);
      }
      ready = true;
      connection.subscribe(onConnection);
      app.subscribe(onApp);
      const renew = () => {
        deps.schedule(() => {
          if (registrar.isConfigured()) void registrar.syncAll(onlineIds());
          renew();
        }, RENEW_CHECK_MS);
      };
      renew();
      onConnection();
      emit();
    },
    async refreshPermission(): Promise<void> {
      if (!system) return;
      const before = permission;
      permission = await system.permission().catch(() => "unknown" as const);
      if (before !== "granted" && notificationsActive(prefs.get(), permission) && !token) await activate(true);
      emit();
    },
    refreshStatuses: () => syncOnline(true),
    async enable(): Promise<EnableResult> {
      if (isDemo() || !system) return "unavailable";
      let result = await system.permission();
      if (result === "undetermined") result = await system.request();
      permission = result;
      if (result !== "granted") {
        emit();
        return "denied";
      }
      await prefs.update({ enabled: true, asked: true });
      await activate(true);
      return token ? "ok" : "unavailable";
    },
    async disable(): Promise<void> {
      if (isDemo()) return;
      await Promise.race([registrar.unregisterAll(onlineIds()), wait(UNREGISTER_WAIT_MS)]);
      registrar.configure(null);
      const offline = connection.computers().filter((item) => item.state !== "online").map((item) => item.id);
      await prefs.update((current) => ({
        enabled: false,
        pendingUnregister: [...new Set([...current.pendingUnregister, ...offline])],
      }));
      if (system) await system.setBadge(0);
      emit();
    },
    async setKind(desktopId: string, kind: PushKindName, on: boolean): Promise<void> {
      if (isDemo()) return;
      await prefs.update((current) => ({
        kinds: { ...current.kinds, [desktopId]: { ...(current.kinds[desktopId] ?? allKinds()), [kind]: on } },
      }));
      if (registrar.isConfigured()) await registrar.sync(desktopId, true);
      else await syncPrefs(desktopId);
    },
    async setLive(desktopId: string, patch: { enabled?: boolean; level?: LiveActivityLevel }): Promise<void> {
      if (isDemo()) return;
      await prefs.update((current) => withLivePrefs(current, desktopId, patch));
      await syncPrefs(desktopId);
    },
    async setSessionMuted(desktopId: string, ref: MutedSessionRef, muted: boolean): Promise<void> {
      if (isDemo() || !desktopId) return;
      await prefs.update((current) => withMutedSession(current, desktopId, ref, muted));
      await syncPrefs(desktopId);
    },
    async clearMutedSessions(desktopId: string): Promise<void> {
      if (isDemo() || !desktopId) return;
      await prefs.update((current) => withoutMutedSessions(current, desktopId));
      await syncPrefs(desktopId);
    },
    isSessionMuted(desktopId: string | null | undefined, provider: string, sessionId: string): boolean {
      return isSessionMutedInPrefs(prefs.get(), desktopId, provider, sessionId);
    },
    setViewing(target: ViewingTarget): void {
      if (isDemo() || !target.desktopId || !target.provider || !target.sessionId) return;
      if (sameViewingTarget(viewing, target)) return;
      const previous = viewing;
      viewing = target;
      if (app.state() === "active") {
        if (previous && previous.desktopId !== target.desktopId && online(previous.desktopId)) {
          presence(previous.desktopId, true, true);
        }
        if (online(target.desktopId)) presence(target.desktopId, true);
        void cleanup();
      }
    },
    clearViewing(target: ViewingTarget): void {
      if (!sameViewingTarget(viewing, target)) return;
      viewing = null;
      if (app.state() === "active" && online(target.desktopId)) {
        presence(target.desktopId, true, true);
      }
    },
    async setHideBody(on: boolean): Promise<boolean> {
      return isDemo() ? false : hideBodySwitch(on);
    },
    async setKeepAlive(on: boolean): Promise<EnableResult> {
      if (isDemo() || !deps.keepAlive) return "unavailable";
      if (on && system) {
        let result = await system.permission();
        if (result === "undetermined") result = await system.request();
        permission = result;
      }
      await prefs.update({ keepAlive: on });
      syncKeepAlive();
      if (on) for (const id of onlineIds()) void refreshPending(id);
      return "ok";
    },
    retry: (id: string) => (isDemo() ? Promise.resolve() : registrar.sync(id, true)),
    dismissPrompt: () => (isDemo() ? Promise.resolve(prefs.get()) : prefs.update({ promptDismissed: true })),
    openSettings: () => system?.openSettings() ?? Promise.resolve(),
    async fetchPending(id: string): Promise<number[] | null> {
      const items = await watch.list(id);
      return items ? items.map((item) => item.id) : null;
    },
  };
}

export type PushController = ReturnType<typeof createPushController>;
