import type { TextKey } from "../../i18n/zh.ts";

export const OUTPUT_CHUNK_MAX_LINES = 40;
export const OUTPUT_CHUNK_MAX_CHARS = 2048;
export const INLINE_FULL_PREVIEW_CHARS = 4000;

const SUPPORTED_PROVIDERS = new Set(["claude", "claudecode", "codex"]);

export type ToolOutputLink = "lan" | "tailscale" | "relay" | null;
export type ToolOutputFailure = "offline" | "oldDesktop" | "unsupportedProvider" | "notFound" | "timeout" | "failed";
export type ToolOutputNotice = { kind: "relayCapped" | "directCapped"; kb: number } | null;

export type ToolOutputAnswer = {
  provider?: string;
  sessionId?: string;
  callId?: string;
  found?: boolean;
  output?: string;
  totalBytes?: number;
  truncated?: boolean;
};

export type ToolOutputLoaded = {
  output: string;
  totalBytes: number;
  truncated: boolean;
  link: ToolOutputLink;
  shownKb: number;
  totalKb: number;
  notice: ToolOutputNotice;
};

export type ToolOutputState =
  | { status: "loading" }
  | { status: "loaded"; data: ToolOutputLoaded }
  | { status: "error"; reason: ToolOutputFailure };

export type OutputChunk = {
  index: number;
  text: string;
  startLine: number;
  endLine: number;
};

export function supportsToolOutputMethod(about: { methods?: unknown } | null | undefined): boolean {
  return Array.isArray(about?.methods) && about.methods.includes("transcript.toolOutput");
}

export function supportsToolOutputProvider(provider: string | null | undefined): boolean {
  return typeof provider === "string" && SUPPORTED_PROVIDERS.has(provider.trim().toLowerCase());
}

export function utf8ByteLength(text: string): number {
  if (!text) return 0;
  if (typeof TextEncoder !== "undefined") return new TextEncoder().encode(text).length;
  let bytes = 0;
  for (let i = 0; i < text.length; i += 1) {
    const code = text.charCodeAt(i);
    if (code < 0x80) bytes += 1;
    else if (code < 0x800) bytes += 2;
    else if (code >= 0xd800 && code <= 0xdbff && i + 1 < text.length) {
      bytes += 4;
      i += 1;
    } else bytes += 3;
  }
  return bytes;
}

export function formatKb(bytes: number): number {
  if (!Number.isFinite(bytes) || bytes <= 0) return 0;
  return Math.max(1, Math.round(bytes / 1024));
}

export function truncationNotice(truncated: boolean, output: string, link: ToolOutputLink): ToolOutputNotice {
  if (!truncated) return null;
  const kb = Math.max(1, formatKb(utf8ByteLength(output)));
  return { kind: link === "lan" || link === "tailscale" ? "directCapped" : "relayCapped", kb };
}

export function canExpandOnWifi(data: ToolOutputLoaded, currentLink: ToolOutputLink): boolean {
  return data.notice?.kind === "relayCapped" && (currentLink === "lan" || currentLink === "tailscale");
}

export function classifyToolOutputError(error: unknown, online: boolean): ToolOutputFailure {
  const code = typeof (error as { code?: unknown })?.code === "string" ? String((error as { code?: unknown }).code) : "";
  const message = error instanceof Error ? error.message : String(error ?? "");
  if (code === "UNKNOWN_METHOD" || code === "METHOD_NOT_FOUND" || code === "NO_METHOD" || code === "no-method" || /unknown method/i.test(message)) return "oldDesktop";
  if (code === "UNSUPPORTED_PROVIDER" || code === "UNSUPPORTED") return "unsupportedProvider";
  if (code === "NOT_FOUND") return "notFound";
  if (!online || code === "DISCONNECTED" || code === "NO_LINK" || code === "OFFLINE" || /not connected|disconnected/i.test(message)) return "offline";
  if (code === "TIMEOUT" || /timed out/i.test(message)) return "timeout";
  return "failed";
}

export function interpretToolOutputAnswer(
  answer: ToolOutputAnswer | null | undefined,
  provider: string,
  link: ToolOutputLink,
): { ok: true; data: ToolOutputLoaded } | { ok: false; reason: ToolOutputFailure } {
  if (!answer || answer.found !== true) {
    return { ok: false, reason: supportsToolOutputProvider(provider) ? "notFound" : "unsupportedProvider" };
  }
  const output = typeof answer.output === "string" ? answer.output : "";
  const shownBytes = utf8ByteLength(output);
  const rawTotal = typeof answer.totalBytes === "number" && Number.isFinite(answer.totalBytes) ? answer.totalBytes : shownBytes;
  const totalBytes = Math.max(rawTotal, shownBytes);
  const truncated = answer.truncated === true;
  return {
    ok: true,
    data: {
      output,
      totalBytes,
      truncated,
      link,
      shownKb: formatKb(shownBytes),
      totalKb: formatKb(totalBytes),
      notice: truncationNotice(truncated, output, link),
    },
  };
}

export function toolOutputErrorKey(reason: ToolOutputFailure): TextKey {
  switch (reason) {
    case "offline":
      return "toolOutputErrOffline";
    case "oldDesktop":
      return "toolOutputErrOldDesktop";
    case "unsupportedProvider":
      return "toolOutputErrUnsupported";
    case "notFound":
      return "toolOutputErrNotFound";
    case "timeout":
      return "toolOutputErrTimeout";
    case "failed":
      return "toolOutputErrFailed";
  }
}

function sliceLinePieces(line: string, maxChars: number): string[] {
  if (line.length <= maxChars) return [line];
  const parts: string[] = [];
  let offset = 0;
  while (offset < line.length) {
    let end = Math.min(line.length, offset + maxChars);
    if (end < line.length) {
      const code = line.charCodeAt(end - 1);
      if (code >= 0xd800 && code <= 0xdbff) end += 1;
    }
    parts.push(line.slice(offset, end));
    offset = end;
  }
  return parts;
}

export function chunkOutput(text: string, maxLines = OUTPUT_CHUNK_MAX_LINES, maxChars = OUTPUT_CHUNK_MAX_CHARS): OutputChunk[] {
  if (!text) return [];
  const lineLimit = Math.max(1, maxLines);
  const charLimit = Math.max(64, maxChars);
  const lines = text.split("\n");
  const chunks: OutputChunk[] = [];
  let buffer: string[] = [];
  let bufferChars = 0;
  let startLine = 1;

  const flush = (endLine: number) => {
    if (!buffer.length) return;
    chunks.push({ index: chunks.length, text: buffer.join("\n"), startLine, endLine });
    buffer = [];
    bufferChars = 0;
  };

  for (let i = 0; i < lines.length; i += 1) {
    const lineNo = i + 1;
    const line = lines[i];
    if (line.length > charLimit) {
      flush(lineNo - 1);
      for (const piece of sliceLinePieces(line, charLimit)) {
        chunks.push({ index: chunks.length, text: piece, startLine: lineNo, endLine: lineNo });
      }
      startLine = lineNo + 1;
      continue;
    }
    const added = buffer.length ? line.length + 1 : line.length;
    if (buffer.length > 0 && (buffer.length >= lineLimit || bufferChars + added > charLimit)) {
      flush(lineNo - 1);
      startLine = lineNo;
    }
    if (!buffer.length) startLine = lineNo;
    buffer.push(line);
    bufferChars += added;
  }
  flush(lines.length);
  return chunks;
}
