import { OFFICIAL_RELAY_URL, hostedAvailable, hostedPushGateway, hostedRelayUrl } from "../../../../../packages/mobile-client/src/hostedRelay.mjs";
import { pushGatewayBase } from "../../../../../packages/mobile-client/src/pushWake.mjs";

export const METHODS = {
  state: "state",
  setConfig: "setConfig",
  setAccessCode: "setAccessCode",
  startPairing: "startPairing",
  cancelPairing: "cancelPairing",
  revoke: "revoke",
  answerPairRequest: "answerPairRequest",
} as const;

export const TOPICS = { state: "state" } as const;

export const DEFAULT_PORT = 47821;

export type RelayMode = "off" | "custom" | "hosted";
export type PushMode = "off" | "custom" | "hosted";
export type LinkKind = "lan" | "tailscale" | "relay";

export interface BridgeConfig {
  enabled: boolean;
  port: number;
  lan: boolean;
  discoverable: boolean;
  relayMode: RelayMode;
  relayUrl: string;
  allowDesktopControl: boolean;
  keepAwake: boolean;
  desktopName: string;
  pushGatewayUrl: string;
  pushMode: PushMode;
}

export const DEFAULT_CONFIG: BridgeConfig = {
  enabled: true,
  port: DEFAULT_PORT,
  lan: true,
  discoverable: true,
  relayMode: hostedAvailable() ? "hosted" : "off",
  relayUrl: "",
  allowDesktopControl: true,
  keepAwake: true,
  desktopName: "",
  pushGatewayUrl: "",
  pushMode: hostedAvailable() ? "hosted" : "custom",
};

export const LEGACY_DEFAULT_FLAGS = { enabled: false, allowDesktopControl: false, keepAwake: false } as const;

export interface DeviceView {
  id: string;
  name: string;
  pairedAt: number;
  lastSeenAt: number;
  link: LinkKind | null;
  pairedName?: string;
  previousName?: string;
  renamedAt?: number;
}

export interface RelayView {
  state: "connecting" | "online" | "offline" | "error" | "stopped";
  error: string | null;
}

export interface BridgeState {
  config: BridgeConfig;
  running: boolean;
  error: string | null;
  port: number | null;
  endpoints: { lan: string[]; tailscale: string[] };
  relay: RelayView | null;
  devices: DeviceView[];
  pairing: { code: string; expiresAt: number } | null;
  pairRequest: { name: string; code: string; expiresAt: number } | null;
  discovering: boolean;
  fingerprint: string | null;
  hasAccessCode: boolean;
  push: { gateway: boolean; registered: number };
  updatedAt: number;
}

export function isRelayUrl(value: unknown): value is string {
  if (typeof value !== "string" || value.length > 512) return false;
  try {
    const url = new URL(value);
    return (url.protocol === "wss:" || url.protocol === "ws:") && !url.search && !url.username && !url.password;
  } catch {
    return false;
  }
}

function flag(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

export function normalizeConfig(patch: unknown, base: BridgeConfig = DEFAULT_CONFIG): BridgeConfig {
  const input = patch && typeof patch === "object" ? (patch as Record<string, unknown>) : {};
  const port = Number(input.port);
  const relayUrl = typeof input.relayUrl === "string" ? input.relayUrl.trim() : base.relayUrl;
  const pushInput = typeof input.pushGatewayUrl === "string" ? input.pushGatewayUrl.trim() : base.pushGatewayUrl;
  const pushGatewayUrl = pushInput === "" ? "" : pushGatewayBase(pushInput) ?? base.pushGatewayUrl;
  return {
    enabled: flag(input.enabled, base.enabled),
    port: Number.isInteger(port) && port >= 1024 && port <= 65535 ? port : base.port,
    lan: flag(input.lan, base.lan),
    discoverable: flag(input.discoverable, base.discoverable),
    relayMode: input.relayMode === "off" || input.relayMode === "custom" || input.relayMode === "hosted" ? input.relayMode : base.relayMode,
    relayUrl: relayUrl === "" || isRelayUrl(relayUrl) ? relayUrl : base.relayUrl,
    allowDesktopControl: flag(input.allowDesktopControl, base.allowDesktopControl),
    keepAwake: flag(input.keepAwake, base.keepAwake),
    desktopName: typeof input.desktopName === "string" ? input.desktopName.trim().slice(0, 64) : base.desktopName,
    pushGatewayUrl,
    pushMode: input.pushMode === "off" || input.pushMode === "custom" || input.pushMode === "hosted" ? input.pushMode : base.pushMode,
  };
}

export function relayUrlOf(config: BridgeConfig, hosted: string = OFFICIAL_RELAY_URL): string {
  if (config.relayMode === "hosted") return hostedRelayUrl(hosted);
  return config.relayMode === "custom" && isRelayUrl(config.relayUrl) ? config.relayUrl : "";
}

export function relayActive(config: BridgeConfig, hosted: string = OFFICIAL_RELAY_URL): boolean {
  return relayUrlOf(config, hosted) !== "";
}

export function pushGatewayOf(config: BridgeConfig, hosted: string = OFFICIAL_RELAY_URL): string {
  if (!hostedAvailable(hosted)) return config.pushGatewayUrl;
  if (config.pushMode === "hosted") return hostedPushGateway(hosted);
  return config.pushMode === "custom" ? config.pushGatewayUrl : "";
}

export class ParamError extends Error {
  readonly code = "BAD_PARAMS";
}

export function text(params: Record<string, unknown>, key: string, max: number, optional = false): string | undefined {
  const value = params[key];
  if (value === undefined && optional) return undefined;
  if (typeof value !== "string" || value.length === 0 || value.length > max) throw new ParamError(`${key} must be text of at most ${max} characters`);
  return value;
}

export function integer(params: Record<string, unknown>, key: string, min: number, max: number, optional = false): number | undefined {
  const value = params[key];
  if (value === undefined && optional) return undefined;
  if (!Number.isInteger(value) || (value as number) < min || (value as number) > max) throw new ParamError(`${key} must be an integer from ${min} to ${max}`);
  return value as number;
}

export function bool(params: Record<string, unknown>, key: string): boolean | undefined {
  const value = params[key];
  if (value === undefined) return undefined;
  if (typeof value !== "boolean") throw new ParamError(`${key} must be true or false`);
  return value;
}

export function sessionRef(params: Record<string, unknown>): { provider: string; sessionId: string } {
  return { provider: text(params, "provider", 32) as string, sessionId: text(params, "sessionId", 256) as string };
}
