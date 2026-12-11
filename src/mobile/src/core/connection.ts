import { candidatesFor, decodePairing, MobileClient, orderCandidates, pairCheckCode, type DesktopInfo, type Endpoints, type LastLink, type LinkKind, type NetworkType, type RelayEndpoint } from "./client.ts";
import { ensureDevice, ensureIdentity, renameDevice } from "./identity.ts";
import { resumeLog } from "./resumeLog.ts";
import { applyLinkSettings, DEFAULT_LINK, reachableFrom, readLinkSettings, type LinkSettings } from "./selfHost.ts";
import { readJson, removeKey, writeJson } from "./storage.ts";

const PAIRED_KEY = "fuyu.paired.v1";
const LINK_KEY = "fuyu.link.v1";
const RETRY_MS = [0, 1000, 3000, 8000, 15000, 30000];
const REUSE_WITHIN_MS = 20_000;
const PROBE_MS = 600;

export type PairedDesktop = { desktop: DesktopInfo; endpoints: Endpoints; pairedAt: number; onboarded: boolean; lastLink?: LastLink };
export type LinkState = "idle" | "connecting" | "online" | "offline";
export type ConnectionSnapshot = {
  loaded: boolean;
  paired: PairedDesktop | null;
  state: LinkState;
  link: LinkKind | null;
  latencyMs: number | null;
  error: string | null;
  deviceName: string | null;
  linkSettings: LinkSettings;
  checkCode: string | null;
};

type Timer = ReturnType<typeof setTimeout>;

export function errorCode(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  if (/not-paired|revoked/.test(message)) return "NOT_PAIRED";
  if (/pairing-expired/.test(message)) return "EXPIRED";
  if (/too-many-devices/.test(message)) return "TOO_MANY";
  if (/^rejected$/.test(message)) return "REJECTED";
  if (/^busy$/.test(message)) return "BUSY";
  const code = (error as { code?: unknown })?.code;
  return typeof code === "string" && code ? code : "FAILED";
}

function mergeEndpoints(stored: Endpoints, welcome: unknown): Endpoints {
  const fresh = (welcome as { endpoints?: Partial<Endpoints> } | null)?.endpoints;
  if (!fresh) return stored;
  const pick = (list: unknown, fallback: string[]) => (Array.isArray(list) && list.every((item) => typeof item === "string") ? (list as string[]) : fallback);
  return { lan: pick(fresh.lan, stored.lan), tailscale: pick(fresh.tailscale, stored.tailscale), relay: "relay" in fresh ? readRelay(fresh.relay, stored.relay) : stored.relay };
}

function readRelay(value: unknown, fallback: RelayEndpoint | null): RelayEndpoint | null {
  if (value === null) return null;
  const relay = value as Partial<RelayEndpoint> | undefined;
  if (typeof relay?.url !== "string" || !/^wss?:\/\//.test(relay.url) || typeof relay.room !== "string" || !relay.room) return fallback;
  return { url: relay.url, room: relay.room, ...(typeof relay.accessCode === "string" && relay.accessCode ? { accessCode: relay.accessCode } : {}) };
}

export class Connection {
  private snap: ConnectionSnapshot = { loaded: false, paired: null, state: "idle", link: null, latencyMs: null, error: null, deviceName: null, linkSettings: DEFAULT_LINK, checkCode: null };
  private listeners = new Set<() => void>();
  private client: MobileClient | null = null;
  private retry: Timer | null = null;
  private attempt = 0;
  private active = true;
  private hiddenAt: number | null = null;
  private loading: Promise<void> | null = null;
  private network: NetworkType = "unknown";
  private cancelled = false;
  private tryingLan = false;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  snapshot = () => this.snap;

  get rpc(): MobileClient | null {
    return this.client?.connected ? this.client : null;
  }

  private set(patch: Partial<ConnectionSnapshot>) {
    this.snap = { ...this.snap, ...patch };
    for (const listener of this.listeners) listener();
  }

  load(): Promise<void> {
    this.loading ??= (async () => {
      const [paired, device, link] = await Promise.all([readJson<PairedDesktop>(PAIRED_KEY), ensureDevice(), readJson<unknown>(LINK_KEY), resumeLog.load()]);
      this.set({ loaded: true, paired: paired?.desktop?.id ? paired : null, deviceName: device.name, linkSettings: readLinkSettings(link) });
      if (this.snap.paired) void this.reconnect();
    })().catch(() => this.set({ loaded: true }));
    return this.loading;
  }

  private candidates(endpoints: Endpoints, last?: LastLink) {
    const page = (globalThis as { location?: { protocol?: string } }).location?.protocol;
    return orderCandidates(candidatesFor(reachableFrom(applyLinkSettings(endpoints, this.snap.linkSettings), page)), { network: this.network, last });
  }

  async pair(code: string): Promise<boolean> {
    let parsed: ReturnType<typeof decodePairing>;
    try {
      parsed = decodePairing(code.trim());
    } catch (error) {
      this.set({ error: errorCode(error) });
      return false;
    }
    return this.connectNew(parsed.desktop, parsed.endpoints, { pairingToken: parsed.token });
  }

  async pairFound(found: { desktop: DesktopInfo; endpoints: Endpoints }): Promise<boolean> {
    if (this.snap.state === "connecting") return false;
    const identity = await ensureIdentity();
    const checkCode = await pairCheckCode(found.desktop.publicKey, identity.publicKey);
    return this.connectNew(found.desktop, found.endpoints, { pairRequest: true }, checkCode);
  }

  cancelPairing() {
    if (this.snap.state !== "connecting" || this.snap.paired) return;
    this.cancelled = true;
    const client = this.client;
    this.client = null;
    client?.close();
  }

  private async connectNew(target: DesktopInfo, endpoints: Endpoints, options: { pairingToken?: string; pairRequest?: boolean }, checkCode: string | null = null): Promise<boolean> {
    this.clearRetry();
    this.cancelled = false;
    this.set({ state: "connecting", error: null, checkCode });
    try {
      const client = await this.makeClient(target);
      const result = await client.connect(this.candidates(endpoints), options);
      const desktop = { ...target, name: target.name || String((result.welcome?.desktop as DesktopInfo | undefined)?.name ?? "") };
      const paired: PairedDesktop = { desktop, endpoints: mergeEndpoints(endpoints, result.welcome), pairedAt: Date.now(), onboarded: false, lastLink: this.lastLink(result) };
      await writeJson(PAIRED_KEY, paired);
      this.set({ checkCode: null });
      this.adopt(client, result.kind, paired);
      return true;
    } catch (error) {
      const failed = this.client;
      this.client = null;
      failed?.close();
      this.set({ state: this.snap.paired ? "offline" : "idle", error: this.cancelled ? null : errorCode(error), link: null, checkCode: null });
      if (this.snap.paired) this.scheduleRetry();
      return false;
    }
  }

  async reconnect(): Promise<void> {
    const paired = this.snap.paired;
    if (!paired || !this.active || this.snap.state === "connecting" || this.client?.connected) return;
    this.clearRetry();
    this.set({ state: "connecting" });
    let client: MobileClient | null = null;
    try {
      client = await this.makeClient(paired.desktop);
      const result = await client.connect(this.candidates(paired.endpoints, paired.lastLink));
      if (this.client !== client || this.snap.paired?.desktop.id !== paired.desktop.id) {
        client.close();
        return;
      }
      const current = this.snap.paired ?? paired;
      const next = { ...current, endpoints: mergeEndpoints(current.endpoints, result.welcome), lastLink: this.lastLink(result) };
      if (JSON.stringify(next) !== JSON.stringify(current)) await writeJson(PAIRED_KEY, next);
      this.adopt(client, result.kind, next);
    } catch (error) {
      if (client && this.client !== client) return;
      this.client = null;
      const code = errorCode(error);
      this.set({ state: "offline", link: null, error: code });
      if (code !== "DENIED" && code !== "NOT_PAIRED") this.scheduleRetry();
    }
  }

  private lastLink(result: { kind: LinkKind; url: string }): LastLink {
    return { kind: result.kind, url: result.url, network: this.network };
  }

  setNetwork(network: NetworkType) {
    if (network === this.network) return;
    this.network = network;
    if (!this.active || !this.snap.paired) return;
    const current = this.client;
    if (current?.connected) {
      if (network === "wifi" && this.snap.link !== "lan") void this.moveToLan(current);
      if (network !== "cellular" || this.snap.link !== "lan") return;
      this.drop(current);
    }
    this.attempt = 0;
    void this.reconnect();
  }

  private async moveToLan(current: MobileClient) {
    const paired = this.snap.paired;
    const lan = paired ? this.candidates(paired.endpoints).filter((candidate) => candidate.kind === "lan") : [];
    if (!paired || !lan.length || this.tryingLan) return;
    this.tryingLan = true;
    const [identity, device] = await Promise.all([ensureIdentity(), ensureDevice()]);
    const trial = new MobileClient({ identity, deviceId: device.id, deviceName: device.name, desktop: paired.desktop });
    let reachable = false;
    try {
      await trial.connect(lan);
      reachable = true;
    } catch {
      reachable = false;
    } finally {
      trial.close();
      this.tryingLan = false;
    }
    if (!reachable || this.client !== current || !current.connected || this.network !== "wifi" || this.snap.link === "lan") return;
    this.drop(current);
    this.attempt = 0;
    await this.reconnect();
  }

  setActive(active: boolean) {
    if (active === this.active) return;
    this.active = active;
    if (!active) {
      this.hiddenAt = Date.now();
      this.clearRetry();
      resumeLog.finish(null, false);
      return;
    }
    const hiddenMs = this.hiddenAt === null ? 0 : Date.now() - this.hiddenAt;
    this.hiddenAt = null;
    this.attempt = 0;
    if (!this.snap.paired) return;
    const current = this.client;
    const reuse = Boolean(current?.connected) && hiddenMs < REUSE_WITHIN_MS;
    resumeLog.start(hiddenMs, reuse);
    if (current && reuse) {
      void this.probe(current);
      return;
    }
    if (current) this.drop(current);
    void this.reconnect();
  }

  private async probe(client: MobileClient) {
    try {
      await client.request("desktop.about", {}, { timeoutMs: PROBE_MS });
      if (this.client === client) resumeLog.finish(this.snap.link, true);
    } catch {
      if (this.client !== client) return;
      resumeLog.reuseFailed();
      this.drop(client);
      void this.reconnect();
    }
  }

  private drop(client: MobileClient) {
    if (this.client === client) this.client = null;
    client.close();
    this.set({ state: "offline", link: null });
  }

  async finishOnboarding(): Promise<void> {
    const paired = this.snap.paired;
    if (!paired || paired.onboarded) return;
    const next = { ...paired, onboarded: true };
    await writeJson(PAIRED_KEY, next);
    this.set({ paired: next });
  }

  async rename(name: string): Promise<void> {
    const device = await renameDevice(name);
    this.set({ deviceName: device.name });
    const current = this.client;
    if (!current?.connected) return;
    this.client = null;
    current.close();
    this.set({ state: "offline", link: null });
    await this.reconnect();
  }

  async setLinkSettings(next: LinkSettings): Promise<void> {
    const settings = readLinkSettings(next);
    await writeJson(LINK_KEY, settings);
    this.set({ linkSettings: settings });
    const current = this.client;
    if (current) this.drop(current);
    this.attempt = 0;
    await this.reconnect();
  }

  async forget(): Promise<void> {
    this.clearRetry();
    const current = this.client;
    this.client = null;
    current?.close();
    await removeKey(PAIRED_KEY);
    this.set({ paired: null, state: "idle", link: null, latencyMs: null, error: null });
  }

  clearError() {
    if (this.snap.error) this.set({ error: null });
  }

  private async makeClient(desktop: DesktopInfo): Promise<MobileClient> {
    const previous = this.client;
    this.client = null;
    previous?.close();
    const [identity, device] = await Promise.all([ensureIdentity(), ensureDevice()]);
    this.client = new MobileClient({ identity, deviceId: device.id, deviceName: device.name, desktop });
    return this.client;
  }

  private adopt(client: MobileClient, kind: LinkKind, paired: PairedDesktop) {
    this.attempt = 0;
    this.set({ paired, state: "online", link: kind, error: null });
    client.onClose(() => {
      if (this.client !== client) return;
      this.client = null;
      this.set({ state: "offline", link: null });
      this.scheduleRetry();
    });
    void this.measure(client);
  }

  private async measure(client: MobileClient) {
    const started = Date.now();
    try {
      await client.request("desktop.about", {}, { timeoutMs: 5000 });
      if (this.client !== client) return;
      this.set({ latencyMs: Date.now() - started });
      resumeLog.finish(this.snap.link, true);
    } catch {
      if (this.client === client) this.set({ latencyMs: null });
    }
  }

  private scheduleRetry() {
    if (!this.active || !this.snap.paired || this.retry) return;
    const delay = RETRY_MS[Math.min(this.attempt, RETRY_MS.length - 1)];
    this.attempt += 1;
    this.retry = setTimeout(() => {
      this.retry = null;
      void this.reconnect();
    }, delay);
  }

  private clearRetry() {
    if (this.retry) clearTimeout(this.retry);
    this.retry = null;
  }
}

export const connection = new Connection();
