import type { DesktopGateway, LinkKind, WakeTarget } from "../index.mjs";

export declare function isTailscaleAddress(address: string): boolean;
export declare function linkKind(remote: string | undefined): LinkKind;
export declare function localEndpoints(port: number, interfaces?: Record<string, { address: string; family: string | number; internal: boolean }[] | undefined>): { lan: string[]; tailscale: string[] };
export declare function startDirectServer(options: { gateway: DesktopGateway; desktopId: string | null; host?: string; port?: number; maxFrameBytes?: number; joinTimeoutMs?: number; handshakeTimeoutMs?: number }): {
  ready: Promise<number>;
  connections(): number;
  close(): Promise<void>;
};
export declare function acceptKey(key: string): string;
export declare function encodeFrame(opcode: number, payload?: Uint8Array): Uint8Array;
export declare class ServerSocket {
  sendText(text: string): boolean;
  close(code?: number, reason?: string): void;
}
export declare function guardSocket(socket: unknown): void;
export declare function upgrade(req: unknown, socket: unknown, headOrOptions?: Uint8Array | { maxFrameBytes?: number }, options?: { maxFrameBytes?: number }): ServerSocket | null;

type Interfaces = Record<string, { address: string; netmask?: string; mac?: string; family: string | number; internal: boolean }[] | undefined>;
export declare function lanAddresses(interfaces?: Interfaces): string[];
export declare function wakeTargets(interfaces?: Interfaces): WakeTarget[];

export { DISCOVERY_PROTOCOL, discoveryTxt } from "../index.mjs";
export interface Announcer {
  ready: Promise<number>;
  rename(name: string): void;
  close(): Promise<void>;
}
export declare function startAnnouncer(options: {
  desktopId: string;
  name?: string;
  publicKey: string;
  port: number;
  addresses?: () => string[];
  mdnsPort?: number;
  multicast?: boolean;
  onError?: (error: Error) => void;
}): Announcer;

export declare const MDNS_GROUP: string;
export declare const MDNS_PORT: number;
export declare const SERVICE_TYPE: string;
export declare const ENUMERATION: string;
export declare const TYPE: Readonly<{ A: number; PTR: number; TXT: number; SRV: number; ANY: number }>;
export interface DnsRecord {
  name: string;
  type: number;
  ttl: number;
  flush?: boolean;
  data: unknown;
}
export interface DnsQuestion {
  name: string;
  type: number;
  unicast?: boolean;
}
export declare function encodeQuery(questions: DnsQuestion[], id?: number): Uint8Array;
export declare function encodeResponse(message: { id?: number; questions?: DnsQuestion[]; answers?: DnsRecord[]; additionals?: DnsRecord[] }): Uint8Array;
export declare function parseMessage(packet: Uint8Array): { id: number; response: boolean; questions: DnsQuestion[]; records: DnsRecord[] };
export declare function serviceRecords(options: { instance: string; host: string; port: number; txt: string[]; addresses: string[]; ttl?: number }): {
  enumeration: DnsRecord;
  ptr: DnsRecord;
  srv: DnsRecord & { data: { port: number; target: string } };
  txt: DnsRecord;
  a: DnsRecord[];
};
export declare function answersFor(questions: DnsQuestion[], records: ReturnType<typeof serviceRecords>): { answers: DnsRecord[]; additionals: DnsRecord[] } | null;
