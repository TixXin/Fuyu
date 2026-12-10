export type JellyMood = "idle" | "sleep" | "running" | "waiting" | "failed" | "done" | "stale";

export const JELLY_ASPECT = 58 / 43;
export const JELLY_BELL = "M5 30.5C5 16 17 7 32 7S59 16 59 30.5c0 3-2.4 5.5-5.4 5.5H10.4C7.4 36 5 33.5 5 30.5Z";
export const JELLY_LOBES = [18, 27.3, 36.7, 46] as const;
export const JELLY_INK = "#1d1b22";
export const JELLY_CHEEK = "#ff8fa0";

const FILL: Record<JellyMood, string> = {
  idle: "#f6e3d3",
  sleep: "#f6e3d3",
  running: "#6db6f4",
  waiting: "#ffcd3c",
  failed: "#f2554c",
  done: "#5ed69e",
  stale: "#a9adb8",
};
const FILL_LIGHT: Partial<Record<JellyMood, string>> = { idle: "#ecdcc8", sleep: "#ecdcc8", stale: "#8f93a0" };

export function jellyFill(mood: JellyMood, light: boolean): string {
  return (light && FILL_LIGHT[mood]) || FILL[mood];
}

export function jellyOutline(mood: JellyMood, light: boolean): string | null {
  return light && (mood === "idle" || mood === "sleep") ? "#b49d82" : null;
}

export function sparkle(cx: number, cy: number, r: number): string {
  return `M${cx} ${cy - r}Q${cx} ${cy} ${cx + r} ${cy}Q${cx} ${cy} ${cx} ${cy + r}Q${cx} ${cy} ${cx - r} ${cy}Q${cx} ${cy} ${cx} ${cy - r}Z`;
}
