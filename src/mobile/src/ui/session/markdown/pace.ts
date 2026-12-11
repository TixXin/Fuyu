export const PACE_STEP_MS = 34;
export const PACE_MAX_MS = 1600;
const MIN_CHUNK = 3;

export function paceChunk(length: number): number {
  const steps = Math.max(1, Math.floor(PACE_MAX_MS / PACE_STEP_MS));
  return Math.max(MIN_CHUNK, Math.ceil(length / steps));
}

export function nextCut(text: string, shown: number, chunk: number): number {
  if (shown >= text.length) return text.length;
  let cut = Math.min(text.length, shown + chunk);
  const space = text.slice(cut, cut + 12).search(/\s/);
  if (space > 0) cut += space;
  const code = text.charCodeAt(cut - 1);
  if (code >= 0xd800 && code <= 0xdbff) cut += 1;
  return Math.min(text.length, cut);
}
