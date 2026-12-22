import { decodePairing, mergeWakeTargets, MobileClient, type DesktopInfo, type Endpoints, type LinkKind, type NetworkType, type WakeTarget } from "./client.ts";
import { ensureDevice, ensureIdentity } from "./identity.ts";
import { candidatesOf, errorCode, mergeEndpoints } from "./link.ts";
import type { PairedDesktop, PendingUnpairQueue } from "./pairStore.ts";
import type { LinkSettings } from "./selfHost.ts";
import { currentWebOriginProblem } from "./webOrigin.ts";

export type PairingHost = {
  demoActive: () => boolean;
  settings: () => LinkSettings;
  network: () => NetworkType;
  isPaired: (id: string) => boolean;
  pairedKey: (id: string) => string | null;
  forget: (id: string) => Promise<unknown>;
  hasOnboarded: () => boolean;
  pendingUnpairs: PendingUnpairQueue;
  adoptPaired: (paired: PairedDesktop, client: MobileClient, kind: LinkKind) => void;
  publish: () => void;
};

export class PairingController {
  pairing = false;
  targetId: string | null = null;
  error: string | null = null;
  checkCode: string | null = null;
  codePending = false;
  private codeAnswer: ((same: boolean) => void) | null = null;
  private client: MobileClient | null = null;
  private attempt = 0;
  private readonly host: PairingHost;

  constructor(host: PairingHost) {
    this.host = host;
  }

  replacementFor(code: string): { id: string; name: string } | null {
    try {
      const { desktop } = decodePairing(code.trim());
      const known = this.host.pairedKey(desktop.id);
      return known !== null && known !== desktop.publicKey ? { id: desktop.id, name: desktop.name } : null;
    } catch {
      return null;
    }
  }

  async pair(code: string, options: { replace?: string } = {}): Promise<boolean> {
    if (this.host.demoActive()) return false;
    let parsed: ReturnType<typeof decodePairing>;
    try {
      parsed = decodePairing(code.trim());
    } catch (error) {
      this.error = errorCode(error);
      this.host.publish();
      return false;
    }
    if (this.conflicts(parsed.desktop)) {
      if (options.replace !== parsed.desktop.id || this.pairing) return this.fail("REPLACE_NEEDED");
      await this.host.forget(parsed.desktop.id);
      if (this.conflicts(parsed.desktop)) return this.fail("REPLACE_NEEDED");
    }
    return this.connectNew(parsed.desktop, parsed.endpoints, { pairingToken: parsed.token }, parsed.wake);
  }

  private conflicts(desktop: DesktopInfo): boolean {
    const known = this.host.pairedKey(desktop.id);
    return known !== null && known !== desktop.publicKey;
  }

  private fail(code: string): false {
    this.error = code;
    this.host.publish();
    return false;
  }

  async pairFound(found: { desktop: DesktopInfo; endpoints: Endpoints }): Promise<boolean> {
    if (this.host.demoActive() || this.pairing) return false;
    if (this.conflicts(found.desktop)) return this.fail("REPLACE_NEEDED");
    const pending = this.host.pendingUnpairs.get(found.desktop.id);
    if (pending) {
      const merged: Endpoints = {
        lan: [...new Set([...found.endpoints.lan, ...pending.endpoints.lan])],
        tailscale: [...new Set([...found.endpoints.tailscale, ...pending.endpoints.tailscale])],
        relay: found.endpoints.relay ?? pending.endpoints.relay,
      };
      await this.host.pendingUnpairs.tryEntry({ ...pending, endpoints: merged });
    }
    return this.connectNew(found.desktop, found.endpoints, { pairRequest: true, confirmCode: (code) => this.askCode(code) });
  }

  answerCode(same: boolean): boolean {
    const answer = this.codeAnswer;
    if (!answer) return false;
    answer(same);
    return true;
  }

  private askCode(code: string): Promise<boolean> {
    this.codeAnswer?.(false);
    return new Promise<boolean>((resolve) => {
      const answer = (same: boolean) => {
        if (this.codeAnswer !== answer) return;
        this.codeAnswer = null;
        this.codePending = false;
        this.host.publish();
        resolve(same);
      };
      this.codeAnswer = answer;
      this.checkCode = code;
      this.codePending = true;
      this.host.publish();
    });
  }

  cancel() {
    if (!this.pairing) return;
    this.attempt += 1;
    const client = this.client;
    this.end();
    this.error = null;
    this.host.publish();
    client?.close();
  }

  clearError(): boolean {
    if (!this.error) return false;
    this.error = null;
    this.host.publish();
    return true;
  }

  private async connectNew(target: DesktopInfo, endpoints: Endpoints, options: { pairingToken?: string; pairRequest?: boolean; confirmCode?: (code: string) => Promise<boolean> }, initialWake?: WakeTarget[]): Promise<boolean> {
    if (this.pairing) return false;
    const blocked = currentWebOriginProblem();
    if (blocked) {
      this.error = blocked;
      this.host.publish();
      return false;
    }
    const attempt = ++this.attempt;
    this.pairing = true;
    this.targetId = target.id;
    this.host.pendingUnpairs.cancelClient(target.id);
    this.error = null;
    this.checkCode = null;
    this.host.publish();
    let client: MobileClient | null = null;
    const stale = () => this.attempt !== attempt || !this.pairing;
    try {
      const [identity, device] = await Promise.all([ensureIdentity(), ensureDevice()]);
      if (stale()) return false;
      client = new MobileClient({ identity, deviceId: device.id, deviceName: device.name, desktop: target });
      this.client = client;
      const result = await client.connect(candidatesOf(endpoints, this.host.settings(), this.host.network()), options);
      if (stale()) {
        void this.undoCancelled(client, desktopOf(target, result.welcome), endpoints, result);
        return false;
      }
      const desktop = desktopOf(target, result.welcome);
      const wake = mergeWakeTargets(initialWake, result.welcome);
      const paired: PairedDesktop = {
        desktop, endpoints: mergeEndpoints(endpoints, result.welcome), pairedAt: Date.now(),
        onboarded: this.host.hasOnboarded(), lastLink: { kind: result.kind, url: result.url, network: this.host.network() },
        ...(wake ? { wake } : {}),
      };
      if (this.host.pendingUnpairs.delete(desktop.id)) this.host.pendingUnpairs.save();
      this.end();
      this.host.adoptPaired(paired, client, result.kind);
      return true;
    } catch (error) {
      client?.close();
      const cancelled = stale();
      if (!cancelled) {
        this.end();
        this.error = pairErrorCode(error, Boolean(options.pairRequest));
        this.host.publish();
      } else if (client && !this.host.isPaired(target.id) && this.targetId !== target.id) {
        void this.host.pendingUnpairs.tryEntry({ desktop: target, endpoints, requestedAt: Date.now() }, true);
      }
      this.host.pendingUnpairs.schedule();
      return false;
    }
  }

  private end() {
    this.codeAnswer?.(false);
    this.client = null;
    this.pairing = false;
    this.targetId = null;
    this.checkCode = null;
  }

  private async undoCancelled(client: MobileClient, desktop: DesktopInfo, endpoints: Endpoints, result: { kind: LinkKind; url: string; welcome: Record<string, unknown> }) {
    client.close();
    if (this.host.isPaired(desktop.id) || this.targetId === desktop.id) return;
    const entry = { desktop, endpoints: mergeEndpoints(endpoints, result.welcome), requestedAt: Date.now(), lastLink: { kind: result.kind, url: result.url, network: this.host.network() } };
    this.host.pendingUnpairs.enqueue(entry);
    this.host.pendingUnpairs.save();
    this.host.publish();
    await this.host.pendingUnpairs.tryEntry(entry);
    this.host.pendingUnpairs.schedule(true);
  }
}

function pairErrorCode(error: unknown, requested: boolean): string {
  const code = errorCode(error);
  return requested && code === "NOT_PAIRED" ? "PAIR_SCAN" : code;
}

function desktopOf(target: DesktopInfo, welcome: Record<string, unknown> | null): DesktopInfo {
  return { ...target, name: target.name || String((welcome?.desktop as DesktopInfo | undefined)?.name ?? "") };
}
