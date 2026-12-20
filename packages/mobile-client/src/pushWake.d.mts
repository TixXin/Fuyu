import type { PushEnvelope } from "./index.mjs";

export type PushPlatform = "apns" | "fcm";
export type PushKind = "approval" | "attention" | "done" | "error";
export interface PushSessionRef {
  provider: string;
  sessionId: string;
}
export interface PushRegistration {
  platform: PushPlatform;
  environment: "production" | "sandbox";
  language: "zh" | "en";
  kinds: PushKind[];
  mutedSessions?: PushSessionRef[];
  prefsVersion?: number;
  grant: string;
  salt: string;
  gateway: string;
  expiresAt: number;
  registeredAt: number;
}
export interface PushGatewayResult {
  ok: boolean;
  status: number;
  code?: string;
  retryable?: boolean;
  retryAfter?: number | null;
}
export interface PushGatewayClient {
  readonly base: string;
  grant(options: { platform: PushPlatform; token: string; environment: string; language: string; wakeKey: Uint8Array; room: string }): Promise<PushGatewayResult & { grant?: string; expiresAt?: number }>;
  wake(options: { grant: string; wakeKey: Uint8Array; kind: "alert" | "update"; envelope: PushEnvelope; collapseId?: string; ttlSeconds: number }): Promise<PushGatewayResult>;
  revoke(options: { grant: string; wakeKey: Uint8Array }): Promise<PushGatewayResult>;
}
export declare const PUSH_GATEWAY_TIMEOUT_MS: number;
export declare function deriveWakeKey(privateKey: CryptoKey, peerPublicKey: string, salt: Uint8Array): Promise<Uint8Array>;
export declare function pushRoomTag(room: string): Promise<string>;
export declare function pushGatewayBase(url: unknown): string | null;
export declare function wakeMessage(fields: { grant: string; ts: number; nonce: string; kind: string; envelope: PushEnvelope; collapseId?: string; ttlSeconds: number }): string;
export declare function revokeMessage(fields: { grant: string; ts: number; nonce: string }): string;
export declare function createPushGatewayClient(options: { url: string; accessCode?: string | null; fetchImpl?: typeof fetch; now?: () => number; timeoutMs?: number }): PushGatewayClient;
