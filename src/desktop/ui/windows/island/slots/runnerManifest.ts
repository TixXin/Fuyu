export interface RunnerManifestEntry {
  readonly id: string;
  readonly owner: string | null;
}

export const RUNNER_REGS_BY_ROOT: Readonly<Record<string, readonly RunnerManifestEntry[]>> = {
  actions: [{ id: "actions.island", owner: "actions" }],
  "agent-status": [{ id: "agent-status.runner", owner: "agents" }],
  "app-notices": [{ id: "app-notices.runner", owner: "app-notices" }],
  ask: [{ id: "ask.runner", owner: "ask" }],
  calendar: [{ id: "calendar.runner", owner: "calendar" }],
  "caps-lock": [{ id: "caps-lock.alert", owner: "caps-lock" }],
  "center-pattern": [
    { id: "center-pattern.runner", owner: "center-pattern" },
    { id: "status-light.runner", owner: null },
  ],
  "claude-usage": [{ id: "claude-usage.rings", owner: "claude-usage" }],
  clipboard: [{ id: "clipboard.runner", owner: "clipboard" }],
  "daily-widgets": [{ id: "daily-widgets.pomodoro", owner: "daily-widgets" }],
  "device-events": [{ id: "device-events.alert", owner: "device-events" }],
  "device-use": [{ id: "device-use.runner", owner: "device-use" }],
  "file-shelf": [{ id: "file-shelf.runner", owner: "file-shelf" }],
  media: [{ id: "media.runner", owner: "music" }],
  messages: [{ id: "messages.runner", owner: "messages" }],
  "peripheral-battery": [
    { id: "peripheral-battery.chip", owner: "peripheral-battery" },
    { id: "peripheral-battery.low-alert", owner: "peripheral-battery" },
  ],
  "plugin-kernel": [
    { id: "plugin-kernel.bar-usage", owner: null },
    { id: "plugin-kernel.bar-mirror", owner: null },
    { id: "plugin-kernel.surface", owner: null },
    { id: "plugin-kernel.collapsed-center", owner: null },
    { id: "local-api.activities", owner: "messages" },
    { id: "local-api.dev-island-actions", owner: null },
    { id: "local-api.bridge", owner: null },
  ],
  screenshot: [{ id: "screenshot.runner", owner: "screenshot" }],
  search: [{ id: "search.runner", owner: "search" }],
  "session-ring": [{ id: "session-ring.runner", owner: "session-ring" }],
  "system-levels": [{ id: "system-levels.alert", owner: "system-levels" }],
  "system-widgets": [{ id: "system-widgets.battery-presence", owner: "system-widgets" }],
  "text-actions": [{ id: "text-actions.runner", owner: "text-actions" }],
  timer: [
    { id: "timer.engine", owner: "timer" },
    { id: "timer.island", owner: "timer" },
  ],
  todos: [{ id: "todos.runner", owner: "todos" }],
  translation: [
    { id: "translation.wiring", owner: "translation" },
    { id: "translation.peek", owner: "translation" },
  ],
  updater: [{ id: "updater.runner", owner: "updater" }],
  "voice-input": [{ id: "voice-input.runner", owner: "voice-input" }],
};

export const ISLAND_MODULE_OWNERS_BY_ROOT: ReadonlyMap<string, readonly (string | null)[]> = new Map([
  ["plugin-kernel", ["messages"]],
]);

export const LINE_MODULE_OWNERS_BY_ROOT: ReadonlyMap<string, readonly (string | null)[]> = new Map([
  ["plugin-kernel", ["messages"]],
]);

export interface TiedSlotOrderEntry {
  readonly slot: "island.collapsed/v1" | "island.notice/v1";
  readonly id: string;
  readonly order: number;
  readonly root: string;
  readonly owner: string;
}

export const TIED_SLOT_ORDER: readonly TiedSlotOrderEntry[] = [
  { slot: "island.collapsed/v1", id: "usage:claudeCode", order: 70, root: "claude-usage", owner: "claude-usage" },
  { slot: "island.collapsed/v1", id: "usage:codex", order: 70, root: "claude-usage", owner: "claude-usage" },
  { slot: "island.collapsed/v1", id: "usage:antigravity", order: 70, root: "claude-usage", owner: "claude-usage" },
  { slot: "island.collapsed/v1", id: "usage:glm", order: 70, root: "claude-usage", owner: "claude-usage" },
  { slot: "island.collapsed/v1", id: "usage:kimi", order: 70, root: "claude-usage", owner: "claude-usage" },
  { slot: "island.collapsed/v1", id: "usage:cursor", order: 70, root: "claude-usage", owner: "claude-usage" },
  { slot: "island.collapsed/v1", id: "usage:hover", order: 70, root: "claude-usage", owner: "claude-usage" },
  { slot: "island.collapsed/v1", id: "timer", order: 70, root: "timer", owner: "timer" },
  { slot: "island.notice/v1", id: "voice", order: 20, root: "voice-input", owner: "voice-input" },
  { slot: "island.notice/v1", id: "local-api.activity", order: 40, root: "plugin-kernel", owner: "messages" },
  { slot: "island.notice/v1", id: "screenshot", order: 40, root: "screenshot", owner: "screenshot" },
  { slot: "island.notice/v1", id: "reminder", order: 60, root: "timer", owner: "timer" },
];

export const DESKTOP_WIDGET_RUNNERS: Readonly<Record<string, readonly string[]>> = {
  todos: ["todos.runner"],
  "next-meeting": ["calendar.runner"],
  "month-calendar": ["calendar.runner"],
  timer: ["timer.island"],
  stopwatch: ["timer.island"],
};

export const SIDE_DOCK_PAGE_RUNNERS: Readonly<Record<string, readonly string[]>> = {
  todo: ["todos.runner"],
  clipboard: ["clipboard.runner"],
  shelf: ["file-shelf.runner"],
  agents: ["agent-status.runner"],
  music: ["media.runner"],
  calendar: ["calendar.runner"],
  timer: ["timer.island"],
  qq: ["messages.runner"],
  screenshots: ["screenshot.runner"],
  translation: ["translation.peek"],
};

export const RUNNER_ROOT_BY_ID: ReadonlyMap<string, string> = new Map(
  Object.entries(RUNNER_REGS_BY_ROOT).flatMap(([root, regs]) => regs.map((reg) => [reg.id, root] as const)),
);

export function runnerOwnersByRoot(): ReadonlyMap<string, readonly (string | null)[]> {
  const result = new Map<string, readonly (string | null)[]>();
  for (const [root, regs] of Object.entries(RUNNER_REGS_BY_ROOT)) {
    const owners: (string | null)[] = [];
    for (const reg of regs) {
      if (!owners.includes(reg.owner)) owners.push(reg.owner);
    }
    result.set(root, owners);
  }
  return result;
}

export function desktopRunnerIdsFor(widgetIds: readonly string[]): Set<string> {
  const ids = new Set<string>();
  for (const widgetId of widgetIds) {
    const runners = DESKTOP_WIDGET_RUNNERS[widgetId];
    if (!runners) continue;
    for (const runnerId of runners) ids.add(runnerId);
  }
  return ids;
}

export function desktopRunnerRootsFor(widgetIds: readonly string[]): Set<string> {
  const roots = new Set<string>();
  for (const runnerId of desktopRunnerIdsFor(widgetIds)) {
    const root = RUNNER_ROOT_BY_ID.get(runnerId);
    if (root) roots.add(root);
  }
  return roots;
}

export function sideDockRunnerIdsFor(pageIds: readonly string[], clipboardScreenshots: boolean): Set<string> {
  const ids = new Set<string>();
  for (const pageId of pageIds) {
    const runners = SIDE_DOCK_PAGE_RUNNERS[pageId];
    if (!runners) continue;
    for (const runnerId of runners) ids.add(runnerId);
    if (pageId === "clipboard" && clipboardScreenshots) ids.add("screenshot.runner");
  }
  return ids;
}

export function sideDockRunnerRootsFor(pageIds: readonly string[], clipboardScreenshots: boolean): Set<string> {
  const roots = new Set<string>();
  for (const runnerId of sideDockRunnerIdsFor(pageIds, clipboardScreenshots)) {
    const root = RUNNER_ROOT_BY_ID.get(runnerId);
    if (root) roots.add(root);
  }
  return roots;
}
