import { createIdentity, DesktopGateway, MobileClient, type CipherEnvelope, type GatewayLink } from "./client.ts";

export type RuntimeFeatures = { subtle: boolean; url: boolean; textDecoder: boolean };
export type SelfCheckResult = { ok: boolean; ms: number; features: RuntimeFeatures; error?: string };

type Socket = {
  send(text: string): void;
  close(): void;
  onmessage: ((event: { data: string }) => void) | null;
  onclose: ((event: { code: number }) => void) | null;
};

const DESKTOP_ID = "self-check-desktop";

export function runtimeFeatures(): RuntimeFeatures {
  let url = false;
  try {
    const parsed = new URL("ws://example.invalid:47821/ws");
    url = parsed.protocol === "ws:" && parsed.port === "47821";
  } catch {
    url = false;
  }
  let textDecoder = false;
  try {
    textDecoder = new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array([0xe6, 0xb5, 0xae])) === "浮";
  } catch {
    textDecoder = false;
  }
  return { subtle: typeof globalThis.crypto?.subtle?.deriveBits === "function", url, textDecoder };
}

function loopback(gateway: DesktopGateway): Socket {
  const socket: Socket = {
    onmessage: null,
    onclose: null,
    send: (text) => setTimeout(() => void connection.receive(JSON.parse(text) as CipherEnvelope), 0),
    close: () => {
      connection.detach();
      setTimeout(() => socket.onclose?.({ code: 1000 }), 0);
    },
  };
  const link: GatewayLink = {
    id: "self-check",
    kind: "lan",
    shared: false,
    send: (envelope) => setTimeout(() => socket.onmessage?.({ data: JSON.stringify(envelope) }), 0),
    close: () => socket.close(),
  };
  const connection = gateway.attach(link);
  return socket;
}

export async function runSelfCheck(now: () => number = Date.now): Promise<SelfCheckResult> {
  const started = now();
  const features = runtimeFeatures();
  try {
    const desktopIdentity = await createIdentity();
    const gateway = new DesktopGateway({
      identity: desktopIdentity,
      desktop: { id: DESKTOP_ID, name: "Self check" },
      handlers: { echo: (params) => params },
    });
    const { token } = gateway.createPairingToken();
    const client = new MobileClient({
      identity: await createIdentity(),
      deviceId: "self-check-phone",
      deviceName: "Self check",
      desktop: { id: DESKTOP_ID, publicKey: desktopIdentity.publicKey },
    });
    await client.connect([{ kind: "lan", url: "ws://self-check.invalid/ws" }], {
      pairingToken: token,
      dial: async (candidate) => ({ kind: candidate.kind, url: candidate.url, ws: loopback(gateway) }),
    });
    const probe = { text: "浮屿 self check", at: started };
    const echoed = await client.request<typeof probe>("echo", probe);
    client.close();
    const ok = echoed.text === probe.text && echoed.at === probe.at;
    return { ok, ms: now() - started, features, ...(ok ? {} : { error: "echo mismatch" }) };
  } catch (error) {
    return { ok: false, ms: now() - started, features, error: error instanceof Error ? error.message : String(error) };
  }
}
