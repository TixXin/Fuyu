import { AppState, Platform } from "react-native";
import type { AgentSessionsAnswer, MobileApprovalsListAnswer } from "../core/client.ts";
import { connection } from "../core/connection.ts";
import { fuyuPush, type LiveNativePayload, type LiveSupportInfo, type LiveTokenEvent } from "../core/pushNative.ts";
import {
  buildPreviewSteps,
  decideLiveTransition,
  selectPhoneLiveState,
  type LiveLevel,
  type LivePreviewStep,
  type PhoneLiveSnapshot,
} from "./liveActivityModel.ts";
import { livePrefsOf, mutedSessionsOf, prefsStore } from "./prefs.ts";

export const PREVIEW_DESKTOP_ID = "fuyu-live-preview";

type ActiveEntry = {
  desktopId: string;
  activityId: string;
  signature: string;
  lastSnapshot: PhoneLiveSnapshot;
  usePushToken: boolean;
};

export function readLiveSupport(): LiveSupportInfo {
  try {
    const info = fuyuPush?.liveSupported?.();
    if (info && typeof info.supported === "boolean") return info;
  } catch {
    return { supported: false, enabled: false, frequentPushes: false };
  }
  return { supported: false, enabled: false, frequentPushes: false };
}

type LiveOrderStamp = { boot?: string; seq?: number };

function toNativePayload(desktopId: string, snapshot: PhoneLiveSnapshot, usePushToken: boolean, now: number, order: LiveOrderStamp = {}): LiveNativePayload {
  return {
    desktopId,
    ts: now,
    ...(order.seq !== undefined && order.boot ? { seq: order.seq, boot: order.boot } : {}),
    state: snapshot.state,
    agent: snapshot.agent,
    category: snapshot.category,
    count: snapshot.count,
    startedAt: snapshot.startedAt,
    computer: snapshot.computer,
    ...(snapshot.title ? { title: snapshot.title } : {}),
    screen: snapshot.screen,
    provider: snapshot.provider,
    sessionId: snapshot.sessionId,
    ...(snapshot.approvalId ? { approvalId: snapshot.approvalId } : {}),
    usePushToken,
  };
}

class LiveActivityManager {
  private started = false;
  private active = new Map<string, ActiveEntry>();
  private idleCleaned = new Set<string>();
  private offs = new Map<string, Array<() => void>>();
  private epochs = new Map<string, number>();
  private tokenSub: { remove(): void } | null = null;
  private previewTimers: Array<ReturnType<typeof setTimeout>> = [];
  private previewStopCb: (() => void) | null = null;

  private async stamp(desktopId: string): Promise<LiveOrderStamp> {
    const rpc = connection.rpcFor(desktopId);
    if (!rpc || connection.snapshot().demo) return {};
    const answer = await rpc.request<{ boot?: unknown; seq?: unknown }>("push.liveOrder").catch(() => null);
    if (answer && typeof answer.boot === "string" && answer.boot && typeof answer.seq === "number" && Number.isSafeInteger(answer.seq) && answer.seq > 0) {
      return { boot: answer.boot, seq: answer.seq };
    }
    return {};
  }

  start(): void {
    if (this.started) return;
    this.started = true;
    this.tokenSub = fuyuPush?.addListener?.("onLiveToken", (event) => {
      void this.reportToken(event);
    }) ?? null;
    connection.subscribe(() => this.onConnection());
    prefsStore.subscribe(() => {
      const prefs = prefsStore.get();
      for (const comp of connection.snapshot().computers) {
        if (!livePrefsOf(prefs, comp.id).enabled) {
          void this.endDesktop(comp.id);
        } else if (comp.state === "online") {
          void this.refreshDesktop(comp.id);
        }
      }
    });
    AppState.addEventListener("change", (state) => {
      if (state === "active") {
        for (const comp of connection.snapshot().computers) {
          if (comp.state === "online") void this.refreshDesktop(comp.id);
        }
      }
    });
    this.onConnection();
  }

  private async reportToken(event: LiveTokenEvent): Promise<void> {
    if (connection.snapshot().demo) return;
    if (!event.desktopId || event.desktopId === PREVIEW_DESKTOP_ID) return;
    const rpc = connection.rpcFor(event.desktopId);
    if (!rpc) return;
    await rpc.request("push.liveToken", {
      activityId: event.activityId,
      token: event.token,
      environment: __DEV__ ? "sandbox" : "production",
      ...(typeof event.frequentPushes === "boolean" ? { frequentPushes: event.frequentPushes } : {}),
    }).catch(() => undefined);
  }

  private async clearRemoteToken(desktopId: string, activityId: string): Promise<void> {
    if (connection.snapshot().demo || desktopId === PREVIEW_DESKTOP_ID) return;
    const rpc = connection.rpcFor(desktopId);
    if (!rpc) return;
    await rpc.request("push.liveToken", {
      activityId,
      token: "",
      environment: __DEV__ ? "sandbox" : "production",
    }).catch(() => undefined);
  }

  private onConnection(): void {
    const snap = connection.snapshot();
    const liveIds = new Set(snap.computers.map((item) => item.id));
    for (const comp of snap.computers) {
      if (comp.state === "online") {
        if (this.epochs.get(comp.id) !== comp.epoch) {
          this.epochs.set(comp.id, comp.epoch);
          this.attach(comp.id);
          void this.refreshDesktop(comp.id);
        }
      } else {
        this.epochs.delete(comp.id);
      }
    }
    for (const id of [...this.offs.keys()]) {
      if (liveIds.has(id)) continue;
      for (const off of this.offs.get(id) ?? []) off();
      this.offs.delete(id);
      this.epochs.delete(id);
      void this.endDesktop(id);
    }
  }

  private attach(desktopId: string): void {
    for (const off of this.offs.get(desktopId) ?? []) off();
    const rpc = connection.rpcFor(desktopId);
    this.offs.set(
      desktopId,
      rpc
        ? [
            rpc.on("agents.changed", () => void this.refreshDesktop(desktopId)),
            rpc.on("approvals.arrived", () => void this.refreshDesktop(desktopId)),
            rpc.on("approvals.closed", () => void this.refreshDesktop(desktopId)),
          ]
        : [],
    );
  }

  async refreshDesktop(desktopId: string): Promise<void> {
    const support = readLiveSupport();
    if (!support.supported) return;
    const snap = connection.snapshot();
    const comp = snap.computers.find((item) => item.id === desktopId);
    if (!comp || comp.state !== "online") return;
    const rpc = connection.rpcFor(desktopId);
    if (!rpc) return;

    const prefs = prefsStore.get();
    const livePrefs = livePrefsOf(prefs, desktopId);
    const current = this.active.get(desktopId);

    if (!livePrefs.enabled) {
      await this.endDesktop(desktopId);
      return;
    }

    const [sessionsRes, approvalsRes] = await Promise.all([
      rpc.request<AgentSessionsAnswer>("agents.sessions").catch(() => null),
      rpc.request<MobileApprovalsListAnswer>("approvals.list").catch(() => null),
    ]);
    if (!sessionsRes) return;

    const now = Date.now();
    const next = selectPhoneLiveState({
      desktopName: comp.paired.desktop.name || "Fuyu",
      sessions: sessionsRes.sessions ?? [],
      approvals: approvalsRes?.approvals ?? [],
      mutedSessions: mutedSessionsOf(prefs, desktopId),
      level: livePrefs.level,
      now,
      wasActive: Boolean(current),
    });

    const action = decideLiveTransition({
      appActive: (AppState.currentState ?? "active") === "active",
      enabled: livePrefs.enabled,
      supported: support.supported && support.enabled,
      currentActive: Boolean(current),
      lastSignature: current?.signature ?? null,
      next,
    });

    const usePushToken = !snap.demo;
    if (action === "start" && next) {
      this.idleCleaned.delete(desktopId);
      const payload = toNativePayload(desktopId, next, usePushToken, now, await this.stamp(desktopId));
      const started = await fuyuPush?.startLiveActivity?.(payload).catch(() => null);
      if (started?.ok && started.activityId) {
        this.active.set(desktopId, { desktopId, activityId: started.activityId, signature: next.signature, lastSnapshot: next, usePushToken });
      }
    } else if (action === "update" && next && current) {
      await fuyuPush?.updateLiveActivity?.(toNativePayload(desktopId, next, current.usePushToken, now, await this.stamp(desktopId))).catch(() => false);
      this.active.set(desktopId, { ...current, signature: next.signature, lastSnapshot: next });
    } else if ((action === "end-done" || action === "end-error") && current) {
      const finalSnap: PhoneLiveSnapshot = next ?? { ...current.lastSnapshot, state: "done", category: "working", count: 0 };
      const dismissAfterSeconds = Platform.OS === "android" ? 0 : 600;
      await fuyuPush?.endLiveActivity?.({ ...toNativePayload(desktopId, finalSnap, current.usePushToken, now, await this.stamp(desktopId)), dismissAfterSeconds }).catch(() => false);
      this.active.delete(desktopId);
      this.idleCleaned.add(desktopId);
      if (current.usePushToken) void this.clearRemoteToken(desktopId, current.activityId);
    } else if (action === "end-immediate") {
      await this.endDesktop(desktopId);
    } else if (!next && !current && !this.idleCleaned.has(desktopId)) {
      this.idleCleaned.add(desktopId);
      await fuyuPush?.endLiveActivity?.({ desktopId, dismissAfterSeconds: 0 }).catch(() => false);
    }
  }

  async endDesktop(desktopId: string): Promise<void> {
    const current = this.active.get(desktopId);
    this.active.delete(desktopId);
    await fuyuPush?.endLiveActivity?.({ desktopId, dismissAfterSeconds: 0 }).catch(() => false);
    if (current?.usePushToken) void this.clearRemoteToken(desktopId, current.activityId);
  }

  stopPreview(): void {
    for (const timer of this.previewTimers) clearTimeout(timer);
    this.previewTimers = [];
    this.previewStopCb?.();
    this.previewStopCb = null;
    void fuyuPush?.endLiveActivity?.({ desktopId: PREVIEW_DESKTOP_ID, dismissAfterSeconds: 0 }).catch(() => false);
  }

  startPreview(options: {
    computer: string;
    level: LiveLevel;
    demoTitle: string;
    onStep: (step: LivePreviewStep | null) => void;
    onDone: () => void;
  }): () => void {
    this.stopPreview();
    const steps = buildPreviewSteps({
      desktopId: PREVIEW_DESKTOP_ID,
      computer: options.computer,
      level: options.level,
      demoTitle: options.demoTitle,
      now: Date.now(),
    });
    let cancelled = false;
    this.previewStopCb = () => {
      cancelled = true;
    };

    const runStep = async (step: LivePreviewStep) => {
      if (cancelled) return;
      options.onStep(step);
      if (step.stage === "start") {
        await fuyuPush?.startLiveActivity?.(step.payload).catch(() => null);
      } else if (step.stage === "done") {
        await fuyuPush?.endLiveActivity?.(step.payload).catch(() => false);
      } else {
        await fuyuPush?.updateLiveActivity?.(step.payload).catch(() => false);
      }
    };

    for (const step of steps) {
      if (step.delayMs === 0) {
        void runStep(step);
      } else {
        this.previewTimers.push(setTimeout(() => void runStep(step), step.delayMs));
      }
    }
    this.previewTimers.push(
      setTimeout(() => {
        if (cancelled) return;
        this.previewTimers = [];
        this.previewStopCb = null;
        options.onStep(null);
        options.onDone();
      }, 20_000),
    );

    return () => this.stopPreview();
  }
}

export const liveActivityManager = new LiveActivityManager();
