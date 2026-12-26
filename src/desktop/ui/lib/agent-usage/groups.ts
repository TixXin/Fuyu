import type { HoverCardLine } from "../../components/IslandHoverCard";
import type { AgentUsage, UsageWindow } from "./types";

type Span = "sevenDay" | "fiveHour";

const GROUPS: readonly { name: string; windows: readonly (readonly [Span, string])[] }[] = [
  { name: "Gemini", windows: [["sevenDay", "gemini7d"], ["fiveHour", "gemini5h"]] },
  { name: "Claude / GPT", windows: [["sevenDay", "3p7d"], ["fiveHour", "3p5h"]] },
];

const GROUPED = new Set(GROUPS.flatMap((group) => group.windows.map(([, name]) => name)));

export type UsageGroup = { name: string; windows: { span: Span; window: UsageWindow }[] };

export function usageGroups(usage: AgentUsage): UsageGroup[] {
  const windows = [usage.fiveHour, usage.sevenDay, ...usage.models].filter((window): window is UsageWindow => window !== null);
  if (windows.some((window) => !GROUPED.has(window.name))) return [];
  return GROUPS.map((group) => ({
    name: group.name,
    windows: group.windows.flatMap(([span, name]) => {
      const window = windows.find((item) => item.name === name);
      return window ? [{ span, window }] : [];
    }),
  })).filter((group) => group.windows.length > 0);
}

export function groupPeaks(usage: AgentUsage): UsageWindow[] {
  return usageGroups(usage).map((group) => group.windows.map(({ window }) => window).reduce((peak, window) => (window.used > peak.used ? window : peak)));
}

export function hoverLineText(line: HoverCardLine): string {
  return line.value ? `${line.text} ${line.value}` : line.text;
}

type RowText = {
  spans: Readonly<Record<Span, string>>;
  names: Readonly<Record<string, string>>;
  value: (window: UsageWindow) => string;
  reset: (window: UsageWindow) => string | null;
  color: (window: UsageWindow) => string;
};

export function usageRows(usage: AgentUsage, text: RowText): HoverCardLine[] {
  const row = (label: string, window: UsageWindow): HoverCardLine => ({
    text: [label, text.reset(window)].filter(Boolean).join(" · "),
    value: text.value(window),
    color: text.color(window),
  });
  const groups = usageGroups(usage);
  if (groups.length > 0) {
    return groups.flatMap((group) => [{ text: group.name, heading: true }, ...group.windows.map(({ span, window }) => row(text.spans[span], window))]);
  }
  const named = (window: UsageWindow | null, fallback: string) => (window ? [row(text.names[window.name] ?? fallback, window)] : []);
  return [...named(usage.sevenDay, text.spans.sevenDay), ...named(usage.fiveHour, text.spans.fiveHour), ...usage.models.flatMap((window) => named(window, window.name))];
}
