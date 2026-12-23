import type { PushRegistration } from "./pushWake.mjs";
export type LinkKind = "lan" | "tailscale" | "relay";

export interface CipherEnvelope {
  type: "cipher";
  alg?: string;
  seq?: number;
  iv: string;
  data: string;
  aad?: string;
  to?: string;
  from?: string;
}

export interface StoredIdentity {
  publicKey: string;
  privateJwk: JsonWebKey;
}

export interface Identity {
  publicKey: string;
  privateJwk?: JsonWebKey;
  keys: { privateKey: CryptoKey; publicKey: CryptoKey };
}

export interface DesktopInfo {
  id: string;
  publicKey: string;
  name?: string;
}

export interface RelayEndpoint {
  url: string;
  room: string;
  accessCode?: string;
}

export interface Endpoints {
  lan: string[];
  tailscale: string[];
  relay: RelayEndpoint | null;
}

export interface Candidate {
  kind: LinkKind;
  url: string;
  room?: string;
  accessCode?: string;
  timeoutMs?: number;
}

export interface PairedDevice {
  id: string;
  name: string;
  publicKey: string;
  pairedAt: number;
  lastSeenAt: number;
  pairedName?: string;
  previousName?: string;
  renamedAt?: number;
  push?: PushRegistration;
}

export interface DeviceStatus extends PairedDevice {
  link: LinkKind | null;
}

export interface GatewayLink {
  id: string;
  kind: LinkKind;
  source?: string;
  shared: boolean;
  send(envelope: CipherEnvelope): void;
  close(code?: number, reason?: string): void;
}

export interface GatewaySession {
  deviceId: string;
  link: GatewayLink;
  verified: boolean;
  seq?: number;
  closing?: boolean;
  data: Map<string, unknown>;
}

export interface HandlerContext {
  deviceId: string;
  session: GatewaySession;
  gateway: DesktopGateway;
  afterReply(fn: () => unknown): void;
}

export type Handler = (params: Record<string, unknown>, context: HandlerContext) => unknown;

export declare class ChannelError extends Error {
  code: string;
}
export declare const CHANNEL_ALG: string;
export declare const DIRECTION: { readonly toDesktop: 1; readonly toMobile: 2 };
export declare class SecureChannel {
  constructor(options: { sendKey: CryptoKey; recvKey: CryptoKey; sendDirection: number; recvDirection: number; nextSendSeq?: number; lastRecvSeq?: number });
  seal(message: unknown, options?: { aad?: string; to?: string }): Promise<CipherEnvelope>;
  open(envelope: CipherEnvelope): Promise<unknown>;
}
export declare function frameIv(direction: number, seq: number): Uint8Array;
export declare function sealFrame(key: CryptoKey, direction: number, seq: number, message: unknown, options?: { aad?: string; to?: string }): Promise<CipherEnvelope>;
export declare function openFrame(key: CryptoKey, direction: number, envelope: CipherEnvelope): Promise<unknown>;

export declare function createIdentity(): Promise<Identity>;
export declare function loadIdentity(stored: StoredIdentity): Promise<Identity>;
export declare function exportPublicKey(key: CryptoKey): Promise<string>;
export declare function fingerprint(publicKey: string): Promise<string>;
export declare const PAIR_PROTOCOL: 2;
export declare const PAIR_WINDOW_MS: number;
export declare function createPairNonce(): string;
export declare function pairCommit(role: "phone" | "desktop", publicKey: string, nonce: string): Promise<string>;
export declare function checkPairCommit(role: "phone" | "desktop", publicKey: string, nonce: unknown, commit: unknown): Promise<boolean>;
export declare function pairSasCode(options: { desktopPublicKey: string; phonePublicKey: string; phoneNonce: string; desktopNonce: string }): Promise<string>;
export declare function runPhonePairing(client: MobileClient, options: { nonce: string; confirmCode(code: string): boolean | Promise<boolean>; timeoutMs?: number }): Promise<{ code: string; welcome: Record<string, unknown> }>;

export declare const DISCOVERY_PROTOCOL: string;
export declare const DISCOVERY_SERVICE: string;
export declare function discoveryTxt(options: { desktopId: string; name?: string; publicKey: string }): string[];
export declare function isPrivateIpv4(address: string): boolean;
export interface DiscoveredService {
  txt: string[] | Record<string, string>;
  addresses: string[];
  port: number;
}
export declare function readDiscovered(service: DiscoveredService): { desktop: DesktopInfo; endpoints: Endpoints } | null;
export declare function randomBytes(length: number): Uint8Array;
export declare function toBase64Url(bytes: Uint8Array | ArrayBuffer): string;
export declare function fromBase64Url(text: string): Uint8Array;
export declare function encodeJson(value: unknown): string;
export declare function decodeJson(text: string): unknown;

export declare class HandshakeError extends Error {
  code: string;
}
export declare const HELLO_ALG: string;
export declare const MAX_CLOCK_SKEW_MS: number;
export declare function handshakeKind(envelope: unknown): string | null;
export declare function createHello(options: { identity: Identity; desktop: DesktopInfo; deviceId: string; deviceName?: string; pairingToken?: string; request?: boolean; pairCommit?: string; now?: number }): Promise<{ envelope: CipherEnvelope; state: unknown }>;
export declare function finishHello(state: unknown, envelope: CipherEnvelope): Promise<{ channel: SecureChannel; welcome: Record<string, unknown> }>;
export declare function acceptHello(options: {
  identity: Identity;
  envelope: CipherEnvelope;
  authorize(hello: { deviceId: string; publicKey: string; nonce: string; name: string; token?: string }): unknown;
  welcome?: Record<string, unknown>;
  now?: number;
  maxSkewMs?: number;
}): Promise<{ ok: boolean; deviceId: string; reason?: string; reply: CipherEnvelope; channel?: SecureChannel }>;

export declare class PairingError extends Error {
  code: string;
}
export declare const LINK_KINDS: readonly LinkKind[];
export declare const PAIRING_PREFIX: string;
export declare const PAIRING_TTL_MS: number;
export declare const MAX_WAKE_TARGETS: number;
export declare const WAKE_PORT: number;
export declare const MAGIC_PACKET_BYTES: number;
export declare function normalizeMac(value: unknown): string | null;
export declare function isWakeBroadcast(value: unknown): boolean;
export declare function broadcastIpv4(address: string, netmask: string): string | null;
export declare function normalizeWakeTarget(value: unknown): import("./protocol.mjs").WakeTarget | null;
export declare function readWakeTargets(list: unknown): import("./protocol.mjs").WakeTarget[];
export declare function encodeWakeTargets(list: unknown): { m: string; b: string }[];
export declare function decodeWakeTargets(list: unknown): import("./protocol.mjs").WakeTarget[];
export declare function mergeWakeTargets(stored: unknown, welcome: unknown): import("./protocol.mjs").WakeTarget[] | undefined;
export declare function buildMagicPacket(mac: unknown): Uint8Array | null;
export declare function planWakePackets(targets: unknown): { mac: string; broadcast: string; port: number }[];

export declare function encodePairing(options: { desktop: DesktopInfo; endpoints: Partial<Endpoints>; token: string; expiresAt: number; wake?: import("./protocol.mjs").WakeTarget[] }): string;
export declare function readEndpoints(body: { lan?: unknown; ts?: unknown; rl?: unknown }): Endpoints;
export declare function decodePairing(text: string, now?: number): { desktop: Required<DesktopInfo>; endpoints: Endpoints; token: string; expiresAt: number; wake?: import("./protocol.mjs").WakeTarget[] };
export declare function candidatesFor(endpoints: Partial<Endpoints>): Candidate[];
export type NetworkType = "wifi" | "cellular" | "unknown";
export interface LastLink {
  kind: LinkKind;
  url?: string;
  network?: NetworkType;
}
export declare function orderCandidates(candidates: Candidate[], options?: { network?: NetworkType; last?: LastLink | null }): Candidate[];

export interface PushOpen {
  screen: "approval" | "session" | "home";
  provider?: string;
  sessionId?: string;
  approvalId?: string;
}
export interface PushPayload {
  id: string;
  ts: number;
  kind: string;
  title: string;
  body: string;
  open?: PushOpen;
  badge?: number;
  closes?: string;
}
export interface PushEnvelope {
  v: number;
  d: string;
  n: string;
  c: string;
}
export declare const PUSH_VERSION: number;
export declare const PUSH_MAX_PLAINTEXT_BYTES: number;
export declare const PUSH_MAX_AGE_MS: number;
export declare const PUSH_MAX_SKEW_MS: number;
export declare const PUSH_SEEN_LIMIT: number;
export declare const PUSH_TITLE_LIMIT: number;
export declare const PUSH_BODY_LIMIT: number;
export declare class PushError extends Error {
  code: "VERSION" | "BAD_TARGET" | "BAD_FRAME" | "BAD_PAYLOAD" | "TOO_LARGE" | "DECRYPT";
}
export declare function derivePushKey(privateKey: CryptoKey, peerPublicKey: string): Promise<Uint8Array>;
export declare function sealPush(options: { key: Uint8Array; desktopId: string; deviceId: string; payload: PushPayload; nonce?: Uint8Array }): Promise<PushEnvelope>;
export declare function openPush(options: { key: Uint8Array; deviceId: string; envelope: PushEnvelope }): Promise<PushPayload>;
export declare const LIVE_STATES: readonly import("./pushWake.mjs").LiveActivityState[];
export declare const LIVE_CATEGORIES: readonly import("./pushWake.mjs").LiveActivityCategory[];
export declare function sealLivePush(options: { key: Uint8Array; desktopId: string; deviceId: string; payload: import("./pushWake.mjs").LivePushPayload; nonce?: Uint8Array }): Promise<PushEnvelope>;
export declare function openLivePush(options: { key: Uint8Array; deviceId: string; envelope: PushEnvelope }): Promise<import("./pushWake.mjs").LivePushPayload>;
export declare function redactPushText(input: string): string;
export interface PushSeen { id: string; at: number }
export declare function judgePush(payload: PushPayload, options?: { now?: number; seen?: readonly (PushSeen | string)[] }): "fresh" | "stale" | "replay";
export declare function rememberPush(seen: readonly (PushSeen | string)[], id: string, now?: number): PushSeen[];

export * from "./pushWake.mjs";
export * from "./hostedRelay.mjs";

export declare const DIRECT_TIMEOUT_MS: number;
export declare const OVERALL_TIMEOUT_MS: number;
export declare class RaceError extends Error {
  code: "NO_LINK";
  failures: { kind: LinkKind; url: string; reason: string }[];
}
export declare function raceLinks<L>(candidates: Candidate[], options: {
  dial(candidate: Candidate, signal: AbortSignal): Promise<L>;
  close?(link: L): void;
  directTimeoutMs?: number;
  overallTimeoutMs?: number;
}): Promise<Candidate & { link: L }>;

export declare const RPC_TIMEOUT_MS: number;
export declare class RpcError extends Error {
  code: string;
}
export declare function createRpcError(code: string, message: string): { code: string; message: string };
export declare function isRequest(message: unknown): boolean;
export declare class RpcClient {
  constructor(options: { send(message: unknown): unknown; timeoutMs?: number });
  request<T = unknown>(method: string, params?: Record<string, unknown>, options?: { timeoutMs?: number }): Promise<T>;
  on(event: string, listener: (...args: unknown[]) => void): () => void;
  handle(message: unknown): void;
  failAll(error: Error): void;
}

export interface PairRequest {
  deviceId: string;
  name: string;
  publicKey: string;
  fingerprint: string;
  code: string;
  link: LinkKind;
  signal: AbortSignal;
}

export interface OutdatedPairRequest {
  name: string;
  link: LinkKind;
}

export declare const MAX_SEEN_NONCES: number;
export declare const DEFAULT_PAIR_BACKOFF_MS: readonly number[];
export declare class DesktopGateway {
  constructor(options: {
    identity: Identity;
    desktop: { id: string; name?: string };
    devices?: PairedDevice[];
    handlers?: Record<string, Handler>;
    welcome?: () => Record<string, unknown>;
    now?: () => number;
    onDevicesChanged?: (devices: DeviceStatus[]) => void;
    onSessionsChanged?: (devices: DeviceStatus[]) => void;
    onPairRequest?: ((request: PairRequest) => boolean | Promise<boolean>) | null;
    onOutdatedPairRequest?: ((request: OutdatedPairRequest) => void) | null;
    refuse?: string | null;
    pairWindowMs?: number;
    maxSeenNonces?: number;
    pairBackoffMs?: readonly number[];
  });
  stats: { replayed: number; rejected: number };
  sessionSeq: number;
  handlers: Record<string, Handler>;
  createPairingToken(ttlMs?: number): { token: string; expiresAt: number };
  cancelPairing(): void;
  hasPendingPairingTokens(): boolean;
  trackHello(linkId: string): () => void;
  hasHelloInFlight(linkId: string): boolean;
  listDevices(): DeviceStatus[];
  revoke(deviceId: string): boolean;
  revokeSelf(session: GatewaySession): boolean;
  patchDevice(deviceId: string, patch: Partial<PairedDevice>): PairedDevice | null;
  attach(link: GatewayLink): { receive(envelope: CipherEnvelope): Promise<void>; detach(): void };
  dropPeer(link: GatewayLink, deviceId: string): void;
  isLinkVerified(link: GatewayLink): boolean;
  isAwaitingPair(link: GatewayLink): boolean;
  emit(event: string, data: unknown, filter?: (session: GatewaySession) => boolean): Promise<number>;
  activeSessions(): GatewaySession[];
}

export interface MobileSocket {
  send(text: string): void;
  close(): void;
  onmessage: ((event: { data: string }) => void) | null;
  onclose: ((event: { code: number }) => void) | null;
}

export declare const HANDSHAKE_TIMEOUT_MS: number;
export declare const PAIR_REQUEST_TIMEOUT_MS: number;
export declare function dialWebSocket(candidate: Candidate, signal: AbortSignal | undefined, options: { WebSocketImpl?: unknown; deviceId: string; desktopId: string }): Promise<{ kind: LinkKind; url: string; ws: WebSocket; peers: unknown[] }>;
export declare class MobileClient {
  constructor(options: { identity: Identity; deviceId: string; deviceName?: string; desktop: DesktopInfo; WebSocketImpl?: unknown; handshakeTimeoutMs?: number });
  readonly deviceId: string;
  readonly connected: boolean;
  connect(candidates: Candidate[], options?: { pairingToken?: string; pairRequest?: boolean; confirmCode?(code: string): boolean | Promise<boolean>; directTimeoutMs?: number; overallTimeoutMs?: number; dial?(candidate: Candidate, signal: AbortSignal): Promise<{ kind: LinkKind; url: string; ws: MobileSocket }> }): Promise<{ kind: LinkKind; url: string; welcome: Record<string, unknown>; checkCode?: string }>;
  request<T = unknown>(method: string, params?: Record<string, unknown>, options?: { timeoutMs?: number }): Promise<T>;
  on(event: string, listener: (data: unknown) => void): () => void;
  onClose(listener: (error: Error) => void): () => void;
  close(): void;
}

export interface RoomProof {
  v: 2;
  pk: string;
  ts: number;
  nonce: string;
  sig: string;
}
export declare const ROOM_V2_PREFIX: string;
export declare function isProvedRoomId(roomId: string): boolean;
export declare function createRoomSecret(): Promise<string>;
export declare function deriveRoomId(roomSecret: string): Promise<string>;
export declare function createRoomProof(options: { roomSecret: string; roomId: string; deviceId: string; now?: number; nonce?: string }): Promise<RoomProof>;

export interface RelayStatus {
  state: "connecting" | "online" | "offline" | "error" | "stopped";
  error: string | null;
}
export declare function connectDesktopRelay(options: {
  gateway: DesktopGateway;
  url: string;
  room: string;
  roomSecret?: string;
  linkId?: string;
  desktopId: string;
  accessCode?: string;
  authToken?: string;
  now?: () => number;
  WebSocketImpl?: unknown;
  onStatus?: (status: RelayStatus) => void;
}): { status(): RelayStatus; close(): void };

export { AGENT_DISPLAY_NAMES, AGENT_NAME_ALIASES, USAGE_DISPLAY_NAMES, agentDisplayName } from "./agentNames.mjs";
export type {
  AgentSessionEntry,
  AgentSessionsAnswer,
  AgentSlashCommand,
  AgentSlashCommandsAnswer,
  AgentSlashCommandSource,
  AgentsUsageChangedEvent,
  DesktopAboutAnswer,
  DesktopKeepAwakeEvent,
  MobileApprovalDecideAnswer,
  MobileApprovalDecideParams,
  MobileApprovalDecision,
  MobileApprovalItem,
  MobileApprovalQuestion,
  MobileApprovalQuestionOption,
  MobileApprovalsListAnswer,
  MobileApprovalSessionAllow,
  MobileApprovalSessionAllowKind,
  PhoneAgentUsage,
  PhoneUsageAnswer,
  PhoneUsageBalance,
  PhoneUsageCredits,
  PhoneUsagePrefs,
  PhoneUsageWallet,
  PhoneUsageWindow,
  QuotaAlertEvent,
  QuotaAlertLevel,
  QuotaWindowKind,
  SessionFailureReason,
  ToolEdit,
  ToolOutputAnswer,
  ToolResultDetail,
  WakeTarget,
} from "./protocol.mjs";
