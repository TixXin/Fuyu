import type { LinkKind } from "./client.ts";
import type { LinkState } from "./link.ts";
import type { LinkMode } from "./selfHost.ts";

export type DiagnosticErrorEntry = {
  code: string;
  at: number | null;
};

export type DiagnosticReportInput = {
  demo?: boolean;
  state: LinkState;
  link: LinkKind | null;
  linkMode: LinkMode;
  latencyMs: number | null;
  protocolVersion: number | string | null;
  appVersion: string | null;
  desktopVersion: string | null;
  platform?: string | null;
  recentErrors: readonly DiagnosticErrorEntry[];
  knownNames?: readonly (string | null | undefined)[];
};

const SECRET_KV_RE = /(\b(?:access[_-]?code|api[_-]?key|auth(?:orization)?|bearer|pairing[_-]?key|passwd|password|private[_-]?key|privatejwk|public[_-]?key|room|secret|token|key)\s*[:=]\s*)(?:"[^"]*"|'[^']*'|[^\s,;&)]+)/gi;
const URL_RE = /\b(?:https?|wss?|ftp|ssh|file):\/\/[^\s"'<>)]+/gi;
const PAIR_CODE_RE = /\bfuyu-pair:[A-Za-z0-9+/=_-]+/gi;
const DEEP_LINK_RE = /\bfuyu:\/\/[^\s"'<>)]+/gi;
const BEARER_RE = /\bBearer\s+[A-Za-z0-9._~+/=-]+/gi;
const JWT_RE = /\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b/g;
const ROOM_ID_RE = /\broom-[A-Za-z0-9_-]{6,}\b/gi;
const EMAIL_RE = /\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b/g;
const PATH_USER_RE = /((?:[A-Za-z]:)?(?:\/|\\)(?:Users|home)(?:\/|\\))([^/\\\s"'<>]+)/gi;
const TILDE_USER_RE = /~([A-Za-z0-9._-]+)(\/|\\)/g;
const IPV6_BRACKET_RE = /\[[0-9a-fA-F:]{2,}\](?::\d{1,5})?/g;
const IPV6_COMPRESSED_RE = /(?<![A-Za-z0-9:])(?:(?:[0-9a-fA-F]{1,4}(?::[0-9a-fA-F]{1,4})*)?::(?:[0-9a-fA-F]{1,4}(?::[0-9a-fA-F]{1,4})*)|(?:[0-9a-fA-F]{1,4}(?::[0-9a-fA-F]{1,4})*)::)(?:%[A-Za-z0-9_.-]+)?(?![A-Za-z0-9:])/g;
const IPV6_FULL_RE = /\b(?:[0-9a-fA-F]{1,4}:){4,7}[0-9a-fA-F]{1,4}\b/g;
const IPV4_RE = /\b(?:\d{1,3}\.){3}\d{1,3}(?::\d{1,5})?\b/g;
const DOMAIN_RE = /\b(?:[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?\.)+[A-Za-z]{2,24}(?::\d{1,5})?\b/g;
const HEX_SECRET_RE = /\b[A-Fa-f0-9]{32,}\b/g;
const LONG_TOKEN_RE = /(?<![A-Za-z0-9._/-])[A-Za-z0-9+/_-]{24,}={0,2}(?![A-Za-z0-9._/-])/g;
const ERROR_CODE_RE = /^[A-Z][A-Z0-9_]+$/;
const ISO_TIME_RE = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z$/;

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function redactNames(text: string, knownNames?: readonly (string | null | undefined)[]): string {
  if (!knownNames?.length) return text;
  const unique = [...new Set(knownNames.map((name) => (typeof name === "string" ? name.trim() : "")).filter((name) => name.length >= 2))]
    .sort((a, b) => b.length - a.length);
  let next = text;
  for (const name of unique) {
    next = next.replace(new RegExp(escapeRegExp(name), "gi"), "[redacted-name]");
  }
  return next;
}

export function sanitizeDiagnosticText(input: string, knownNames?: readonly (string | null | undefined)[]): string {
  let out = redactNames(input, knownNames);
  out = out.replace(PAIR_CODE_RE, "[redacted-pairing]");
  out = out.replace(DEEP_LINK_RE, "[redacted-link]");
  out = out.replace(URL_RE, "[redacted-url]");
  out = out.replace(BEARER_RE, "Bearer [redacted-token]");
  out = out.replace(JWT_RE, "[redacted-token]");
  out = out.replace(SECRET_KV_RE, "$1[redacted-secret]");
  out = out.replace(ROOM_ID_RE, "[redacted-room]");
  out = out.replace(EMAIL_RE, "[redacted-email]");
  out = out.replace(PATH_USER_RE, "$1[redacted-user]");
  out = out.replace(TILDE_USER_RE, "~[redacted-user]$2");
  out = out.replace(IPV6_BRACKET_RE, "[redacted-ip]");
  out = out.replace(IPV6_COMPRESSED_RE, "[redacted-ip]");
  out = out.replace(IPV6_FULL_RE, "[redacted-ip]");
  out = out.replace(IPV4_RE, "[redacted-ip]");
  out = out.replace(DOMAIN_RE, "[redacted-host]");
  out = out.replace(HEX_SECRET_RE, "[redacted-key]");
  out = out.replace(LONG_TOKEN_RE, (match) => {
    if (ERROR_CODE_RE.test(match) || ISO_TIME_RE.test(match)) return match;
    return "[redacted-key]";
  });
  return out;
}

export function extractDesktopVersion(about: unknown): { protocolVersion: number | null; desktopVersion: string | null } {
  const data = about as { protocol?: unknown; desktopVersion?: unknown; version?: unknown; bridgeVersion?: unknown } | null | undefined;
  const protocolVersion = typeof data?.protocol === "number" && Number.isFinite(data.protocol) ? data.protocol : null;
  const rawVersion = [data?.desktopVersion, data?.version, data?.bridgeVersion].find(
    (item): item is string => typeof item === "string" && item.trim().length > 0,
  );
  return { protocolVersion, desktopVersion: rawVersion ? rawVersion.trim() : null };
}

function linkLabel(link: LinkKind | null): string | null {
  if (link === "lan") return "LAN";
  if (link === "tailscale") return "Tailscale";
  if (link === "relay") return "Relay";
  return null;
}

function modeLabel(mode: LinkMode): string {
  if (mode === "selfHost") return "self-host";
  return mode;
}

function formatUtc(at: number | null): string {
  if (at === null || !Number.isFinite(at)) return "unknown-time";
  return new Date(at).toISOString().replace(/\.\d{3}Z$/, "Z");
}

export function buildDiagnosticsInputForComputer(options: {
  snap: {
    state: LinkState;
    link: LinkKind | null;
    latencyMs: number | null;
    error: string | null;
    deviceName: string | null;
    linkSettings: { mode: LinkMode };
    focusId: string | null;
    computers: readonly {
      id: string;
      state: LinkState;
      link: LinkKind | null;
      latencyMs: number | null;
      error: string | null;
      paired: { desktop: { name?: string | null } };
    }[];
  };
  about: unknown;
  recentErrors: readonly DiagnosticErrorEntry[];
  appVersion: string | null;
  platform?: string | null;
}): DiagnosticReportInput {
  const { snap, about, recentErrors, appVersion, platform } = options;
  const focused = snap.focusId ? snap.computers.find((item) => item.id === snap.focusId) ?? null : null;
  const state = focused ? focused.state : snap.state;
  const link = focused ? focused.link : snap.link;
  const latencyMs = focused ? focused.latencyMs : snap.latencyMs;
  const activeError = focused ? focused.error : snap.error;
  const { protocolVersion, desktopVersion } = extractDesktopVersion(about);
  const errors = recentErrors.length ? recentErrors : activeError ? [{ code: activeError, at: null }] : [];
  return {
    state,
    link,
    linkMode: snap.linkSettings.mode,
    latencyMs,
    protocolVersion,
    appVersion,
    desktopVersion,
    platform: platform ?? null,
    recentErrors: errors,
    knownNames: [snap.deviceName, ...snap.computers.map((item) => item.paired.desktop.name)],
  };
}

export function buildDemoDiagnosticsInput(
  appVersion: string | null,
  platform?: string | null,
  now = Date.UTC(2026, 11, 15, 12, 0, 0),
): DiagnosticReportInput {
  return {
    demo: true,
    state: "online",
    link: "lan",
    linkMode: "auto",
    latencyMs: 6,
    protocolVersion: 1,
    appVersion: appVersion?.trim() || "0.0.0-demo",
    desktopVersion: "0.0.0-demo",
    platform: platform ?? null,
    recentErrors: [{ code: "TIMEOUT", at: now - 10 * 60_000 }],
    knownNames: [],
  };
}

export function formatDiagnosticsReport(input: DiagnosticReportInput): string {
  const via = linkLabel(input.link);
  const connectionLine = via ? `${input.state} (${via})` : input.state;
  const latencyLine = typeof input.latencyMs === "number" && Number.isFinite(input.latencyMs) ? `${Math.round(input.latencyMs)} ms` : "unknown";
  const protocolLine = input.protocolVersion !== null && input.protocolVersion !== undefined && String(input.protocolVersion).trim()
    ? String(input.protocolVersion).trim()
    : "unknown";
  const appBase = input.appVersion?.trim() || "unknown";
  const appLine = input.platform?.trim() ? `${appBase} (${input.platform.trim()})` : appBase;
  const desktopLine = input.desktopVersion?.trim() || "unknown";

  const lines: string[] = ["Fuyu Mobile Diagnostics"];
  if (input.demo) lines.push("Mode: demo (sample data)");
  lines.push(`Connection: ${connectionLine}`);
  lines.push(`Link mode: ${modeLabel(input.linkMode)}`);
  lines.push(`Latency: ${latencyLine}`);
  lines.push(`Protocol: ${protocolLine}`);
  lines.push(`App version: ${appLine}`);
  lines.push(`Desktop version: ${desktopLine}`);

  const errors = input.recentErrors.filter((entry) => entry.code.trim().length > 0);
  if (errors.length === 0) {
    lines.push("Recent errors: none");
  } else {
    lines.push("Recent errors:");
    for (const entry of errors) {
      lines.push(`- ${formatUtc(entry.at)} ${entry.code.trim()}`);
    }
  }

  return sanitizeDiagnosticText(lines.join("\n"), input.knownNames);
}
