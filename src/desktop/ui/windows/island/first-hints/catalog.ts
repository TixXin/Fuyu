import type { HintSpec } from "./hints.ts";

export const FIRST_HINTS: readonly HintSpec[] = [
  { id: "agent", signal: "agent", max: 3, gapDays: 1, action: { kind: "connectTools" } },
  { id: "message", signal: "message", max: 3, gapDays: 1 },
  { id: "tuck", signal: "tuck", max: 3, gapDays: 1 },
  { id: "collapsedMenu", afterOpens: 5, max: 2, gapDays: 3 },
  { id: "pageSwipe", afterOpens: 12, max: 2, gapDays: 3, when: ({ pageSwipe }) => pageSwipe },
  { id: "expandShortcut", afterOpens: 25, max: 2, gapDays: 3, when: ({ islandExpandShortcut }) => islandExpandShortcut === "", action: { kind: "settings", section: "shortcuts" } },
  { id: "quietMode", afterOpens: 40, max: 2, gapDays: 3, action: { kind: "settings", section: "behaviorPower" } },
];
