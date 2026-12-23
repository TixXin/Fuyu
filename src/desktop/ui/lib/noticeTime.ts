const MS_PER_LETTER = 120;
const LONGEST_MS = 15_000;

export function noticeTime(text: string, least: number): number {
  return Math.max(least, Math.min(LONGEST_MS, text.length * MS_PER_LETTER));
}
