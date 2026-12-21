import type { ComputerSnapshot, ConnectionSnapshot } from "../connection.ts";
import type { DesktopLink } from "../link.ts";
import type { PairedDesktop } from "../pairStore.ts";
import type { LinkSettings } from "../selfHost.ts";
import { createDemoClient, type DemoClient } from "./demoClient.ts";
import { DEMO_DESKTOP_ID, type DemoLang, type RpcEndpoint } from "./types.ts";

export class DemoSession {
  private client: DemoClient | null = null;
  private epoch = 0;
  private startedAt = 0;
  private readonly nextEpoch: () => number;

  constructor(nextEpoch: () => number) {
    this.nextEpoch = nextEpoch;
  }

  get active(): boolean {
    return this.client !== null;
  }

  get rpc(): RpcEndpoint | null {
    return this.client;
  }

  rpcFor(id: string | null | undefined): RpcEndpoint | null {
    return this.client && (!id || id === DEMO_DESKTOP_ID) ? this.client : null;
  }

  enter(lang: DemoLang, links: Iterable<DesktopLink>): boolean {
    if (this.client) return this.setLang(lang);
    this.client = createDemoClient({ lang });
    this.epoch = this.nextEpoch();
    this.startedAt = Date.now();
    for (const link of links) {
      link.setActive(false, 0);
      if (link.client) link.drop(link.client);
    }
    return true;
  }

  setLang(lang: DemoLang): boolean {
    if (!this.client?.setLang(lang)) return false;
    this.epoch = this.nextEpoch();
    return true;
  }

  exit(): boolean {
    const client = this.client;
    if (!client) return false;
    this.client = null;
    client.close();
    return true;
  }

  snapshot(loaded: boolean, linkSettings: LinkSettings): ConnectionSnapshot | null {
    const client = this.client;
    if (!client) return null;
    const paired: PairedDesktop = {
      desktop: { id: DEMO_DESKTOP_ID, publicKey: "", name: client.desktopName },
      endpoints: { lan: [], tailscale: [], relay: null },
      pairedAt: this.startedAt,
      onboarded: true,
    };
    const computer: ComputerSnapshot = {
      id: DEMO_DESKTOP_ID,
      paired,
      state: "online",
      link: "lan",
      latencyMs: 6,
      error: null,
      lastSeenAt: null,
      epoch: this.epoch,
    };
    return {
      loaded,
      paired,
      state: "online",
      link: "lan",
      network: "wifi",
      latencyMs: 6,
      error: null,
      deviceName: client.phoneName,
      linkSettings,
      checkCode: null,
      codePending: false,
      computers: [computer],
      focusId: DEMO_DESKTOP_ID,
      pairing: false,
      pairError: null,
      pendingUnpairIds: [],
      forgettingIds: [],
      demo: true,
    };
  }
}
