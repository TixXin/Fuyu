export const MAX_VOICE_DURATION_MS = 55_000;

export type VoiceLocale = "zh-CN" | "en-US";
export type VoiceErrorKind =
  | "permission"
  | "no-speech"
  | "network"
  | "no-service"
  | "language"
  | "limit"
  | "interrupted"
  | "busy"
  | "unknown";

export type TextSelection = { start: number; end: number };

const ASCII_WORD_END = /[A-Za-z0-9]$/;
const ASCII_WORD_START = /^[A-Za-z0-9]/;

export function defaultVoiceLocale(appLang: "zh" | "en"): VoiceLocale {
  return appLang === "zh" ? "zh-CN" : "en-US";
}

export function toggleVoiceLocale(locale: VoiceLocale): VoiceLocale {
  return locale === "zh-CN" ? "en-US" : "zh-CN";
}

function normalizeTag(tag: string): string {
  return tag.trim().toLowerCase().replace(/_/g, "-");
}

export function localeMatchesList(locale: VoiceLocale, list: readonly string[] | null | undefined): boolean {
  if (!list || list.length === 0) return false;
  const target = normalizeTag(locale);
  const langPrefix = target.split("-")[0];
  return list.some((item) => {
    const normalized = normalizeTag(item);
    if (normalized === target) return true;
    if (langPrefix === "zh") return normalized === "zh" || normalized.startsWith("zh-hans") || normalized.startsWith("zh-cn");
    return normalized === langPrefix || normalized.startsWith(`${langPrefix}-`);
  });
}

export function pickRecognitionMode(input: {
  supportsOnDevice: boolean;
  installedLocales?: readonly string[] | null;
  locale: VoiceLocale;
}): "on-device" | "cloud" {
  if (!input.supportsOnDevice) return "cloud";
  if (localeMatchesList(input.locale, input.installedLocales)) return "on-device";
  return "cloud";
}

export function classifyVoiceError(code: string | undefined, message?: string, elapsedMs = 0): VoiceErrorKind {
  const normalized = (code ?? "").toLowerCase();
  const detail = (message ?? "").toLowerCase();
  if (normalized === "not-allowed" || /permission|denied|authorized/i.test(detail)) return "permission";
  if (normalized === "service-not-allowed") return "no-service";
  if (normalized === "language-not-supported") return "language";
  if (normalized === "network" || /network|offline|internet/i.test(detail)) return "network";
  if (normalized === "interrupted" || normalized === "audio-capture") return "interrupted";
  if (normalized === "too-many-requests") return "limit";
  if (normalized === "speech-timeout") return elapsedMs >= MAX_VOICE_DURATION_MS - 5_000 ? "limit" : "no-speech";
  if (normalized === "no-speech" || normalized === "nomatch") return "no-speech";
  if (normalized === "busy") return "busy";
  return "unknown";
}

export function normalizeVolume(raw: number): number {
  if (!Number.isFinite(raw)) return 0;
  const clamped = Math.max(-2, Math.min(10, raw));
  return Math.max(0, Math.min(1, (clamped + 2) / 12));
}

function joinWithSmartSpace(left: string, right: string): string {
  if (!left) return right;
  if (!right) return left;
  if (ASCII_WORD_END.test(left) && ASCII_WORD_START.test(right)) return `${left} ${right}`;
  return `${left}${right}`;
}

export function mergeSpeechResult(
  finalSegments: readonly string[],
  lastFinalChunk: string,
  incoming: string,
  isFinal: boolean,
): { finalSegments: string[]; lastFinalChunk: string; interimText: string } {
  const trimmed = incoming.trim();
  const segments = [...finalSegments];
  if (!trimmed) return { finalSegments: segments, lastFinalChunk, interimText: "" };
  if (!isFinal) return { finalSegments: segments, lastFinalChunk, interimText: trimmed };
  if (trimmed === lastFinalChunk) return { finalSegments: segments, lastFinalChunk, interimText: "" };
  const last = segments.length > 0 ? segments[segments.length - 1] : "";
  if (last && trimmed.startsWith(last)) {
    segments[segments.length - 1] = trimmed;
    return { finalSegments: segments, lastFinalChunk: trimmed, interimText: "" };
  }
  if (last && last.endsWith(trimmed)) return { finalSegments: segments, lastFinalChunk: trimmed, interimText: "" };
  segments.push(trimmed);
  return { finalSegments: segments, lastFinalChunk: trimmed, interimText: "" };
}

export function composeTranscript(finalSegments: readonly string[], interimText: string): string {
  let result = "";
  for (const part of finalSegments) {
    const clean = part.trim();
    if (clean) result = joinWithSmartSpace(result, clean);
  }
  const interim = interimText.trim();
  if (interim && !result.endsWith(interim)) result = joinWithSmartSpace(result, interim);
  return result.trim();
}

export function insertTranscriptAtSelection(
  existing: string,
  selection: TextSelection | null,
  transcript: string,
): { text: string; cursor: number } {
  const clean = transcript.trim();
  if (!clean) {
    const cursor = selection && selection.end >= 0 && selection.end <= existing.length ? selection.end : existing.length;
    return { text: existing, cursor };
  }
  const valid = selection && selection.start >= 0 && selection.end >= selection.start && selection.end <= existing.length;
  const start = valid ? selection.start : existing.length;
  const end = valid ? selection.end : existing.length;
  const before = existing.slice(0, start);
  const after = existing.slice(end);
  const needsLeadSpace = before.length > 0 && ASCII_WORD_END.test(before) && ASCII_WORD_START.test(clean);
  const needsTailSpace = after.length > 0 && ASCII_WORD_END.test(clean) && ASCII_WORD_START.test(after);
  const inserted = `${needsLeadSpace ? " " : ""}${clean}${needsTailSpace ? " " : ""}`;
  const cursor = before.length + (needsLeadSpace ? 1 : 0) + clean.length;
  return { text: `${before}${inserted}${after}`, cursor };
}

export function voiceCardMaxHeight(windowHeight: number): number {
  if (!Number.isFinite(windowHeight) || windowHeight <= 0) return 240;
  return Math.min(260, Math.max(160, Math.round(windowHeight * 0.34)));
}
