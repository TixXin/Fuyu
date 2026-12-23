export interface RunnerManifestEntry {
  readonly id: string;
  readonly owner: string | null;
}

export const RUNNER_REGS_BY_ROOT: Readonly<Record<string, readonly RunnerManifestEntry[]>> = {
  "agent-status": [{ id: "agent-status.runner", owner: "agents" }],
  calendar: [{ id: "calendar.runner", owner: "calendar" }],
  clipboard: [{ id: "clipboard.runner", owner: "clipboard" }],
  "file-shelf": [{ id: "file-shelf.runner", owner: "file-shelf" }],
  media: [{ id: "media.runner", owner: "music" }],
  messages: [{ id: "messages.runner", owner: "messages" }],
  screenshot: [{ id: "screenshot.runner", owner: "screenshot" }],
  timer: [
    { id: "timer.engine", owner: "timer" },
    { id: "timer.island", owner: "timer" },
  ],
  todos: [{ id: "todos.runner", owner: "todos" }],
  translation: [
    { id: "translation.wiring", owner: "translation" },
    { id: "translation.peek", owner: "translation" },
  ],
};

export const DESKTOP_WIDGET_RUNNERS: Readonly<Record<string, readonly string[]>> = {
  todos: ["todos.runner"],
  "next-meeting": ["calendar.runner"],
  "month-calendar": ["calendar.runner"],
  timer: ["timer.island"],
  stopwatch: ["timer.island"],
  music: ["media.runner"],
  lyrics: ["media.runner"],
  "clipboard-recent": ["clipboard.runner"],
  shelf: ["file-shelf.runner"],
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
