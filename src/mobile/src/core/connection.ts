import type { DesktopInfo, Endpoints, LinkKind, NetworkType } from "./client.ts";
import { DEMO_DESKTOP_ID, DemoSession, type DemoLang, type RpcEndpoint } from "./demo/index.ts";
import { setDemoMode } from "./demoGuard.ts";
import { ensureDevice, renameDevice } from "./identity.ts";
import { DesktopLink, type LinkHost, type LinkState } from "./link.ts";
import { PairingController } from "./pairingFlow.ts";
import { PendingUnpairQueue, readFocusId, readPairedList, readPendingUnpairs, requestRemoteUnpair, resolveInitialFocus, writeFocusId, writePairedList, type PairedDesktop, type UnpairOutcome } from "./pairStore.ts";
import { resumeLog } from "./resumeLog.ts";
import { DEFAULT_LINK, readLinkSettings, type LinkSettings } from "./selfHost.ts";
import { readJson, writeJson } from "./storage.ts";

export { errorCode } from "./link.ts";
export type { LinkState } from "./link.ts";
export type { PairedDesktop, PendingUnpair, UnpairOutcome } from "./pairStore.ts";

const LINK_KEY = "fuyu.link.v1";

export type ComputerSnapshot = { id: string; paired: PairedDesktop; state: LinkState; link: LinkKind | null; latencyMs: number | null; error: string | null; lastSeenAt: number | null; epoch: number };
export type ConnectionSnapshot = {
  loaded: boolean; paired: PairedDesktop | null; state: LinkState; link: LinkKind | null; network: NetworkType; latencyMs: number | null; error: string | null;
  deviceName: string | null; linkSettings: LinkSettings; checkCode: string | null; codePending: boolean; computers: ComputerSnapshot[]; focusId: string | null;
  pairing: boolean; pairError: string | null; pendingUnpairIds: string[]; forgettingIds: string[]; demo: boolean;
};

export function computerOf(snap: Pick<ConnectionSnapshot, "computers" | "focusId">, id?: string | null): ComputerSnapshot | null {
  const wanted = id ?? snap.focusId;
  return snap.computers.find((item) => item.id === wanted) ?? null;
}

export function onlineCount(snap: Pick<ConnectionSnapshot, "computers">): number {
  return snap.computers.filter((item) => item.state === "online").length;
}

export class Connection {
  private loaded = false;
  private deviceName: string | null = null;
  private linkSettings: LinkSettings = DEFAULT_LINK;
  private links = new Map<string, DesktopLink>();
  private forgetting = new Set<string>();
  private focusId: string | null = null;
  private active = true;
  private hiddenAt: number | null = null;
  private network: NetworkType = "unknown";
  private loading: Promise<void> | null = null;
  private saving: Promise<void> = Promise.resolve();
  private listeners = new Set<() => void>();
  private forgotten = new Set<(id: string) => void | Promise<void>>();
  private epochs = 0;
  private readonly demo = new DemoSession(() => ++this.epochs);
  private snap: ConnectionSnapshot;
  private readonly pendingUnpairs: PendingUnpairQueue;
  private readonly pairingFlow: PairingController;

  private readonly host: LinkHost = {
    settings: () => this.linkSettings,
    network: () => this.network,
    active: () => this.active && !this.demo.active,
    reportsResume: (id) => id === this.focusId,
    notify: () => this.publish(),
    persist: () => { if (!this.demo.active) this.save(); },
    nextEpoch: () => ++this.epochs,
  };

  constructor() {
    this.pendingUnpairs = new PendingUnpairQueue({
      settings: () => this.linkSettings,
      network: () => this.network,
      active: () => this.active && !this.demo.active,
      isPaired: (id) => this.links.has(id),
      isPairingTarget: (id) => this.pairingFlow.targetId === id,
      notify: () => this.publish(),
      persist: (task) => { this.saving = this.saving.then(task).catch(() => undefined); },
      awaitPersist: () => this.saving,
    });
    this.pairingFlow = new PairingController({
      demoActive: () => this.demo.active,
      settings: () => this.linkSettings,
      network: () => this.network,
      isPaired: (id) => this.links.has(id),
      pairedKey: (id) => this.links.get(id)?.paired.desktop.publicKey ?? null,
      forget: (id) => this.forget(id),
      hasOnboarded: () => [...this.links.values()].some((link) => link.paired.onboarded),
      pendingUnpairs: this.pendingUnpairs,
      adoptPaired: (paired, client, kind) => {
        this.links.get(paired.desktop.id)?.close();
        const link = new DesktopLink(this.host, paired);
        this.links.set(paired.desktop.id, link);
        this.focusId ??= paired.desktop.id;
        link.adopt(client, kind, paired);
      },
      publish: () => this.publish(),
    });
    this.snap = this.build();
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  snapshot = () => this.snap;

  get rpc(): RpcEndpoint | null {
    return this.demo.rpc ?? this.focused()?.rpc ?? null;
  }

  rpcFor(id: string | null | undefined): RpcEndpoint | null {
    if (this.demo.active) return this.demo.rpcFor(id);
    if (id === DEMO_DESKTOP_ID) return null;
    return (id ? this.links.get(id) : this.focused())?.rpc ?? null;
  }

  onForget(listener: (id: string) => void | Promise<void>): () => void {
    this.forgotten.add(listener);
    return () => this.forgotten.delete(listener);
  }

  private focused(): DesktopLink | null {
    return (this.focusId ? this.links.get(this.focusId) : null) ?? null;
  }

  private build(): ConnectionSnapshot {
    const demoSnap = this.demo.snapshot(this.loaded, this.linkSettings);
    if (demoSnap) return demoSnap;
    const focus = this.focused();
    const computers = [...this.links.values()].map((link): ComputerSnapshot => ({ id: link.id, paired: link.paired, state: link.state, link: link.kind, latencyMs: link.latencyMs, error: link.error, lastSeenAt: link.paired.lastSeenAt ?? null, epoch: link.epoch }));
    return {
      loaded: this.loaded, paired: focus?.paired ?? null, state: focus ? focus.state : this.pairingFlow.pairing ? "connecting" : "idle",
      link: focus?.kind ?? null, network: this.network, latencyMs: focus?.latencyMs ?? null, error: this.pairingFlow.error ?? focus?.error ?? null,
      deviceName: this.deviceName, linkSettings: this.linkSettings, checkCode: this.pairingFlow.checkCode, codePending: this.pairingFlow.codePending, computers, focusId: focus?.id ?? null,
      pairing: this.pairingFlow.pairing, pairError: this.pairingFlow.error, pendingUnpairIds: this.pendingUnpairs.ids(), forgettingIds: [...this.forgetting], demo: false,
    };
  }

  private publish() {
    this.snap = this.build();
    for (const listener of this.listeners) listener();
  }

  private save() {
    const list = [...this.links.values()].map((link) => link.paired);
    const focus = this.focusId;
    this.saving = this.saving.then(() => Promise.all([writePairedList(list), writeFocusId(focus)]).then(() => undefined)).catch(() => undefined);
  }

  load(): Promise<void> {
    this.loading ??= (async () => {
      const [list, device, link, savedFocus] = await Promise.all([readPairedList(), ensureDevice(), readJson<unknown>(LINK_KEY), readFocusId(), resumeLog.load()]);
      const pairedIds = new Set(list.map((item) => item.desktop.id));
      const pending = await readPendingUnpairs(pairedIds);
      this.deviceName = device.name;
      this.linkSettings = readLinkSettings(link);
      for (const paired of list) this.links.set(paired.desktop.id, new DesktopLink(this.host, paired));
      this.pendingUnpairs.load(pending);
      this.focusId = resolveInitialFocus(list, savedFocus);
      this.loaded = true;
      this.publish();
      if (!this.demo.active) {
        for (const item of this.links.values()) void item.reconnect();
        this.pendingUnpairs.resume();
      }
    })().catch(() => {
      this.loaded = true;
      this.publish();
    });
    return this.loading;
  }

  enterDemo(lang: DemoLang = "zh") {
    this.cancelPairing();
    this.pendingUnpairs.pause();
    if (!this.demo.enter(lang, this.links.values())) return;
    setDemoMode(true);
    resumeLog.enterDemo();
    this.publish();
  }

  setDemoLang(lang: DemoLang) {
    if (this.demo.setLang(lang)) this.publish();
  }

  exitDemo() {
    if (!this.demo.exit()) return;
    setDemoMode(false);
    resumeLog.exitDemo();
    this.publish();
    for (const listener of this.forgotten) listener(DEMO_DESKTOP_ID);
    if (!this.active) return;
    for (const item of this.links.values()) void item.reconnect();
    this.pendingUnpairs.resume();
  }

  focus(id: string) {
    if (this.demo.active || !this.links.has(id) || this.focusId === id) return;
    this.focusId = id;
    this.publish();
    this.saving = this.saving.then(() => writeFocusId(id)).catch(() => undefined);
  }

  pair(code: string, options?: { replace?: string }): Promise<boolean> {
    return this.pairingFlow.pair(code, options);
  }

  replacementFor(code: string): { id: string; name: string } | null {
    return this.demo.active ? null : this.pairingFlow.replacementFor(code);
  }

  pairFound(found: { desktop: DesktopInfo; endpoints: Endpoints }): Promise<boolean> {
    return this.pairingFlow.pairFound(found);
  }

  cancelPairing() {
    this.pairingFlow.cancel();
  }

  answerCheckCode(same: boolean): boolean {
    return this.pairingFlow.answerCode(same);
  }

  async reconnect(id?: string): Promise<void> {
    if (this.demo.active) return;
    const targets = id ? [this.links.get(id)] : [...this.links.values()];
    await Promise.all(targets.map((link) => link?.retryNow()));
  }

  setNetwork(network: NetworkType) {
    if (network === this.network) return;
    this.network = network;
    this.publish();
    if (this.demo.active) return;
    for (const link of this.links.values()) link.setNetwork(network);
    this.pendingUnpairs.resume();
  }

  setActive(active: boolean) {
    if (active === this.active) return;
    this.active = active;
    if (!active) {
      this.hiddenAt = Date.now();
      if (this.demo.active) return;
      this.pendingUnpairs.pause();
      resumeLog.finish(null, false);
      for (const link of this.links.values()) link.setActive(false, 0);
      return;
    }
    const hiddenMs = this.hiddenAt === null ? 0 : Date.now() - this.hiddenAt;
    this.hiddenAt = null;
    if (this.demo.active) return;
    for (const link of this.links.values()) link.setActive(true, hiddenMs);
    this.pendingUnpairs.resume();
  }

  async finishOnboarding(): Promise<void> {
    if (this.demo.active) return;
    for (const link of this.links.values()) link.markOnboarded();
  }

  async rename(name: string): Promise<void> {
    if (this.demo.active) return;
    const device = await renameDevice(name);
    this.deviceName = device.name;
    this.publish();
    await Promise.all([...this.links.values()].filter((link) => link.client?.connected).map((link) => link.restart()));
  }

  async setLinkSettings(next: LinkSettings): Promise<void> {
    if (this.demo.active) return;
    const settings = readLinkSettings(next);
    await writeJson(LINK_KEY, settings);
    this.linkSettings = settings;
    this.publish();
    await Promise.all([...this.links.values()].map((link) => link.restart()));
  }

  async forget(id?: string): Promise<UnpairOutcome> {
    if (this.demo.active) { this.exitDemo(); return "removed"; }
    const queueOffline = typeof id === "string";
    const ids = (id ? [id] : [...this.links.keys()]).filter((gone) => !this.forgetting.has(gone));
    for (const gone of ids) this.forgetting.add(gone);
    if (ids.length) this.publish();
    let [anyQueued, anySlow, anyUnsupported] = [false, false, false];
    try {
      for (const gone of ids) {
        const link = this.links.get(gone);
        if (!link) continue;
        const outcome = await requestRemoteUnpair(link.rpc, link.error);
        if ((outcome === "queued" || outcome === "slow") && queueOffline) {
          anySlow ||= outcome === "slow";
          anyQueued ||= outcome === "queued";
          this.pendingUnpairs.enqueue({ desktop: link.paired.desktop, endpoints: link.paired.endpoints, requestedAt: Date.now(), lastLink: link.paired.lastLink });
        } else {
          if (outcome === "unsupported") anyUnsupported = true;
          this.pendingUnpairs.delete(link.id);
        }
        link.close();
        this.links.delete(gone);
      }
      if (!queueOffline) this.pendingUnpairs.pause();
      if (this.focusId && !this.links.has(this.focusId)) this.focusId = this.links.keys().next().value ?? null;
      this.publish();
      this.save();
      this.pendingUnpairs.save();
      await this.saving;
      await Promise.allSettled(
        ids.flatMap((gone) =>
          [...this.forgotten].map((listener) => Promise.resolve().then(() => listener(gone))),
        ),
      );
      if (anyQueued || anySlow) this.pendingUnpairs.schedule(true);
      return anyUnsupported ? "unsupported" : anySlow ? "slow" : anyQueued ? "queued" : "removed";
    } finally {
      for (const gone of ids) this.forgetting.delete(gone);
      if (ids.length) this.publish();
    }
  }

  flushPendingUnpairs(): Promise<void> {
    return this.pendingUnpairs.flush();
  }

  clearError() {
    if (this.pairingFlow.clearError()) return;
    this.focused()?.clearError();
  }
}

export const connection = new Connection();
