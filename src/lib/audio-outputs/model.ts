export const AUDIO_OUTPUT_KINDS = [
  "bluetooth",
  "headphones",
  "headset",
  "speaker",
  "monitor",
  "usb",
  "other",
] as const;

export type AudioOutputKind = (typeof AUDIO_OUTPUT_KINDS)[number];

export type AudioOutputDevice = {
  id: string;
  name: string;
  kind: AudioOutputKind;
  isDefault: boolean;
};

const VALID_KINDS = new Set<string>(AUDIO_OUTPUT_KINDS);

function isAudioOutputKind(value: unknown): value is AudioOutputKind {
  return typeof value === "string" && VALID_KINDS.has(value);
}

export function normalizeAudioOutputs(raw: unknown): AudioOutputDevice[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const devices: AudioOutputDevice[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const record = item as Record<string, unknown>;
    const id = typeof record.id === "string" ? record.id.trim() : "";
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const rawName = typeof record.name === "string" ? record.name.trim() : "";
    devices.push({
      id,
      name: rawName || id,
      kind: isAudioOutputKind(record.kind) ? record.kind : "other",
      isDefault: Boolean(record.isDefault),
    });
  }
  return orderAudioOutputs(devices);
}

export function orderAudioOutputs(devices: readonly AudioOutputDevice[]): AudioOutputDevice[] {
  return [...devices].sort((left, right) => {
    if (left.isDefault !== right.isDefault) return left.isDefault ? -1 : 1;
    const nameDiff = left.name.toLowerCase().localeCompare(right.name.toLowerCase());
    if (nameDiff !== 0) return nameDiff;
    return left.id.localeCompare(right.id);
  });
}

export function defaultAudioOutput(devices: readonly AudioOutputDevice[]): AudioOutputDevice | null {
  return devices.find((device) => device.isDefault) ?? devices[0] ?? null;
}

export function markDefaultAudioOutput(
  devices: readonly AudioOutputDevice[],
  id: string,
): AudioOutputDevice[] {
  if (!devices.some((device) => device.id === id)) return [...devices];
  return devices.map((device) => ({ ...device, isDefault: device.id === id }));
}

export function shortOutputName(name: string, maxLength = 24): string {
  const trimmed = name.trim();
  if (trimmed.length <= maxLength) return trimmed;
  return `${trimmed.slice(0, Math.max(1, maxLength - 1)).trimEnd()}…`;
}
