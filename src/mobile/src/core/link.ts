import { candidatesFor, mergeWakeTargets, MobileClient, orderCandidates, readEndpoints, type Endpoints, type LastLink, type LinkKind, type NetworkType, type RelayEndpoint } from "./client.ts";
import { diagnosticErrors } from "./diagnosticErrors.ts";
import { ensureDevice, ensureIdentity } from "./identity.ts";
import type { PairedDesktop } from "./pairStore.ts";
import { resumeLog } from "./resumeLog.ts";
import { cleartextAllowed } from "./localCleartext.ts";
import { applyLinkSettings, reachableFrom, relayErrorKey, type LinkSettings } from "./selfHost.ts";

const RETRY_MS = [0, 1000, 3000, 8000, 15000, 30000];
const PROBE_MS = 600;
const REUSE_WITHIN_MS = 20_000;

export type LinkState = "idle" | "connecting" | "online" | "offline";

export type LinkHost = {
  settings: () => LinkSettings;
  network: () => NetworkType;
  active: () => boolean;
  reportsResume: (id: string) => boolean;
  notify: () => void;
  persist: () => void;
  nextEpoch: () => number;
};

function relayFailureCode(error: unknown): string | null {
  const failures = (error as { failures?: unknown })?.failures;
  if (!Array.isArray(failures)) return null;
  let fallback: string | null = null;
  for (const item of failures) {
    const entry = item as { kind?: unknown; reason?: unknown };
    if (typeof entry?.reason !== "string") continue;
    if (!relayErrorKey(entry.reason)) continue;
    if (entry.kind === "relay") return entry.reason;
    fallback ??= entry.reason;
  }
  return fallback;
}

export function errorCode(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  if (/not-paired|revoked/.test(message)) return "NOT_PAIRED";
  if (/^records-unreadable$/.test(message)) return "RECORDS_UNREADABLE";
  if (/pairing-expired/.test(message)) return "EXPIRED";
  if (/too-many-devices/.test(message)) return "TOO_MANY";
  if (/^rejected$/.test(message)) return "REJECTED";
  if (/^busy$/.test(message)) return "BUSY";
  if (/^(pair-closed|upgrade-required)$/.test(message)) return "PAIR_SCAN";
  if (/^rate-limited$/.test(message)) return "PAIR_LIMIT";
  if (/^cancelled$/.test(message) || (error as { code?: unknown })?.code === "PAIR_COMMIT") return "PAIR_MISMATCH";
  if (/^timeout$/.test(message)) return "TIMEOUT";
  const code = (error as { code?: unknown })?.code;
  if (typeof code === "string" && relayErrorKey(code)) return code;
  const relayFailure = relayFailureCode(error);
  if (relayFailure) return relayFailure;
  if (relayErrorKey(message)) return message;
  return typeof code === "string" && code ? code : "FAILED";
}

export function mergeEndpoints(stored: Endpoints, welcome: unknown): Endpoints {
  const fresh = (welcome as { endpoints?: Partial<Endpoints> } | null)?.endpoints;
  if (!fresh || typeof fresh !== "object") return stored;
  return { lan: readList(fresh.lan, stored.lan), tailscale: readList(fresh.tailscale, stored.tailscale), relay: "relay" in fresh ? readRelay(fresh.relay, stored.relay) : stored.relay };
}

function readList(list: unknown, fallback: string[]): string[] {
  if (!Array.isArray(list)) return fallback;
  try {
    return readEndpoints({ lan: list }).lan;
  } catch {
    return fallback;
  }
}

function readRelay(value: unknown, fallback: RelayEndpoint | null): RelayEndpoint | null {
  if (value === null) return null;
  const relay = value as Partial<RelayEndpoint> | undefined;
  if (!relay || typeof relay !== "object") return fallback;
  try {
    return readEndpoints({ rl: { u: relay.url, r: relay.room, a: relay.accessCode } }).relay ?? fallback;
  } catch {
    return fallback;
  }
}

export function candidatesOf(endpoints: Endpoints, settings: LinkSettings, network: NetworkType, last?: LastLink) {
  const page = (globalThis as { location?: { protocol?: string } }).location?.protocol;
  const candidates = candidatesFor(reachableFrom(applyLinkSettings(endpoints, settings), page)).filter((candidate) => cleartextAllowed(candidate.url));
  return orderCandidates(candidates, { network, last });
}

export class DesktopLink {
  paired: PairedDesktop;
  state: LinkState = "idle";
  kind: LinkKind | null = null;
  latencyMs: number | null = null;
  error: string | null = null;
  epoch = 0;
  client: MobileClient | null = null;
  private readonly host: LinkHost;
  private retry: ReturnType<typeof setTimeout> | null = null;
  private attempt = 0;
  private tryingLan = false;
  private closed = false;

  constructor(host: LinkHost, paired: PairedDesktop) {
    this.host = host;
    this.paired = paired;
  }

  get id(): string {
    return this.paired.desktop.id;
  }

  get rpc(): MobileClient | null {
    return this.client?.connected ? this.client : null;
  }

  private patch(change: Partial<Pick<DesktopLink, "state" | "kind" | "latencyMs" | "error">>) {
    Object.assign(this, change);
    this.host.notify();
  }

  private candidates(endpoints: Endpoints, last?: LastLink) {
    return candidatesOf(endpoints, this.host.settings(), this.host.network(), last);
  }

  private lastLink(result: { kind: LinkKind; url: string }): LastLink {
    return { kind: result.kind, url: result.url, network: this.host.network() };
  }

  private async makeClient(): Promise<MobileClient> {
    const previous = this.client;
    this.client = null;
    previous?.close();
    const [identity, device] = await Promise.all([ensureIdentity(), ensureDevice()]);
    this.client = new MobileClient({ identity, deviceId: device.id, deviceName: device.name, desktop: this.paired.desktop });
    return this.client;
  }

  adopt(client: MobileClient, kind: LinkKind, paired: PairedDesktop) {
    this.client = client;
    this.attempt = 0;
    this.epoch = this.host.nextEpoch();
    this.paired = { ...paired, lastSeenAt: Date.now() };
    this.host.persist();
    this.patch({ state: "online", kind, error: null });
    client.onClose((err) => {
      if (this.client !== client) return;
      this.client = null;
      this.markSeen();
      const closedCode = errorCode(err);
      if (err != null) diagnosticErrors.record(closedCode);
      this.patch({ state: "offline", kind: null, ...(relayErrorKey(closedCode) ? { error: closedCode } : {}) });
      this.scheduleRetry();
    });
    void this.measure(client);
  }

  private markSeen() {
    this.paired = { ...this.paired, lastSeenAt: Date.now() };
    this.host.persist();
  }

  async reconnect(): Promise<void> {
    if (this.closed || !this.host.active() || this.state === "connecting" || this.client?.connected) return;
    this.clearRetry();
    this.patch({ state: "connecting" });
    const paired = this.paired;
    let client: MobileClient | null = null;
    try {
      client = await this.makeClient();
      const result = await client.connect(this.candidates(paired.endpoints, paired.lastLink));
      if (this.closed || this.client !== client) {
        client.close();
        return;
      }
      const current = this.paired;
      const wake = mergeWakeTargets(current.wake, result.welcome);
      const next: PairedDesktop = {
        ...current,
        endpoints: mergeEndpoints(current.endpoints, result.welcome),
        lastLink: this.lastLink(result),
        ...(wake ? { wake } : {}),
      };
      this.adopt(client, result.kind, next);
    } catch (error) {
      if (this.closed || (client && this.client !== client)) return;
      this.client = null;
      const code = errorCode(error);
      diagnosticErrors.record(code);
      this.patch({ state: "offline", kind: null, error: code });
      if (code !== "DENIED" && code !== "NOT_PAIRED") this.scheduleRetry();
    }
  }

  setNetwork(network: NetworkType) {
    if (!this.host.active()) return;
    const current = this.client;
    if (current?.connected) {
      if (network === "wifi" && this.kind !== "lan") void this.moveToLan(current);
      if (network !== "cellular" || this.kind !== "lan") return;
      this.drop(current);
    }
    this.attempt = 0;
    void this.reconnect();
  }

  private async moveToLan(current: MobileClient) {
    const paired = this.paired;
    const lan = this.candidates(paired.endpoints).filter((candidate) => candidate.kind === "lan");
    if (!lan.length || this.tryingLan) return;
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
    if (this.closed || !reachable || this.client !== current || !current.connected || this.host.network() !== "wifi" || this.kind === "lan") return;
    this.drop(current);
    this.attempt = 0;
    await this.reconnect();
  }

  setActive(active: boolean, hiddenMs: number) {
    if (!active) {
      this.clearRetry();
      return;
    }
    this.attempt = 0;
    const current = this.client;
    const reuse = Boolean(current?.connected) && hiddenMs < REUSE_WITHIN_MS;
    if (this.host.reportsResume(this.id)) resumeLog.start(hiddenMs, reuse);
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
      if (this.client === client && this.host.reportsResume(this.id)) resumeLog.finish(this.kind, true);
    } catch {
      if (this.client !== client) return;
      if (this.host.reportsResume(this.id)) resumeLog.reuseFailed();
      this.drop(client);
      void this.reconnect();
    }
  }

  drop(client: MobileClient) {
    if (this.client === client) this.client = null;
    if (client.connected) this.markSeen();
    client.close();
    this.patch({ state: "offline", kind: null });
  }

  restart(): Promise<void> {
    const current = this.client;
    if (current) this.drop(current);
    this.attempt = 0;
    return this.reconnect();
  }

  markOnboarded() {
    if (this.paired.onboarded) return;
    this.paired = { ...this.paired, onboarded: true };
    this.host.persist();
    this.host.notify();
  }

  retryNow() {
    this.attempt = 0;
    return this.reconnect();
  }

  close() {
    this.closed = true;
    this.clearRetry();
    const current = this.client;
    this.client = null;
    current?.close();
  }

  clearError() {
    if (this.error) this.patch({ error: null });
  }

  private async measure(client: MobileClient) {
    const started = Date.now();
    try {
      await client.request("desktop.about", {}, { timeoutMs: 5000 });
      if (this.client !== client) return;
      this.patch({ latencyMs: Date.now() - started });
      if (this.host.reportsResume(this.id)) resumeLog.finish(this.kind, true);
    } catch {
      if (this.client === client) this.patch({ latencyMs: null });
    }
  }

  private scheduleRetry() {
    if (this.closed || !this.host.active() || this.retry) return;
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
