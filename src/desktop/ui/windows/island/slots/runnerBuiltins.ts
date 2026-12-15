import { BUILTIN } from "@fuyu/plugin-base/client/slots";
import { createCatalogModuleLoader, createLazySlotComponent, ownerForFeatureRoot } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { builtinPlugins, builtinSwitchesSettled, whenBuiltinSwitchesReady } from "../../../features/plugin-kernel/builtinSwitches";
import { defineSlot } from "../../../features/plugin-kernel/slots";

type RunnerStubProps = {
  settings?: { agentLightStyle?: string };
};

interface RunnerRegistration {
  readonly id: string;
  readonly owner?: string | null;
  readonly when?: (props: RunnerStubProps) => boolean;
}

const runnerSlot = defineSlot<RunnerStubProps>("island.runner/v1");
export const runnerModules = import.meta.glob("../../../features/*/plugin/runners.tsx");
export const runnerLoader = createCatalogModuleLoader(runnerModules, "runner");

const RUNNER_REGS_BY_ROOT: Readonly<Record<string, readonly RunnerRegistration[]>> = {
  actions: [{ id: "actions.island" }],
  "agent-status": [{ id: "agent-status.runner" }],
  "app-notices": [{ id: "app-notices.runner" }],
  ask: [{ id: "ask.runner" }],
  calendar: [{ id: "calendar.runner" }],
  "caps-lock": [{ id: "caps-lock.alert" }],
  "center-pattern": [
    { id: "center-pattern.runner" },
    { id: "status-light.runner", owner: null, when: (props) => props.settings?.agentLightStyle === "mark" },
  ],
  "claude-usage": [{ id: "claude-usage.rings" }],
  clipboard: [{ id: "clipboard.runner" }],
  "daily-widgets": [{ id: "daily-widgets.pomodoro", owner: null }],
  "device-events": [{ id: "device-events.alert" }],
  "device-use": [{ id: "device-use.runner" }],
  "file-shelf": [{ id: "file-shelf.runner" }],
  "island-bridge": [
    { id: "local-api.dev-island-actions", owner: null },
    { id: "local-api.bridge", owner: null },
  ],
  "local-api": [{ id: "local-api.activities", owner: "messages" }],
  media: [{ id: "media.runner" }],
  messages: [{ id: "messages.runner" }],
  "peripheral-battery": [
    { id: "peripheral-battery.chip", owner: null },
    { id: "peripheral-battery.low-alert", owner: null },
  ],
  "plugin-kernel": [
    { id: "plugin-kernel.bar-usage", owner: null },
    { id: "plugin-kernel.bar-mirror", owner: null },
    { id: "plugin-kernel.surface", owner: null },
    { id: "plugin-kernel.collapsed-center", owner: null },
  ],
  screenshot: [{ id: "screenshot.runner" }],
  search: [{ id: "search.runner" }],
  "session-ring": [{ id: "session-ring.runner" }],
  "system-levels": [{ id: "system-levels.alert" }],
  "system-widgets": [{ id: "system-widgets.battery-presence", owner: null }],
  "text-actions": [{ id: "text-actions.runner" }],
  timer: [{ id: "timer.engine" }, { id: "timer.island" }],
  todos: [{ id: "todos.runner" }],
  translation: [{ id: "translation.wiring" }, { id: "translation.peek" }],
  updater: [{ id: "updater.runner" }],
  "voice-input": [{ id: "voice-input.runner" }],
};

const registeredRoots = new Set<string>();

export function registerBuiltinRunners(roots?: ReadonlySet<string>): void {
  for (const record of runnerLoader.records) {
    if (roots && !roots.has(record.root)) continue;
    if (registeredRoots.has(record.root)) continue;
    registeredRoots.add(record.root);
    const defaultOwner = ownerForFeatureRoot(record.root);
    const regs = RUNNER_REGS_BY_ROOT[record.root] ?? [{ id: `${record.root}.runner` }];
    for (const reg of regs) {
      const owner = reg.owner !== undefined ? reg.owner : defaultOwner;
      const LazyRunner = createLazySlotComponent<RunnerStubProps>(
        owner,
        () =>
          owner === null
            ? runnerLoader.loadRoot(record.root, null, true)
            : runnerLoader.loadRoot(record.root, builtinPlugins(), builtinSwitchesSettled()),
        reg.when,
      );
      runnerSlot.add({ id: reg.id, component: LazyRunner }, owner ?? BUILTIN);
    }
  }
}

export async function ensureFeatureRunners(roots: ReadonlySet<string>): Promise<void> {
  if (roots.size === 0) return;
  registerBuiltinRunners(roots);
  await whenBuiltinSwitchesReady();
  await runnerLoader.sync(builtinPlugins(), builtinSwitchesSettled(), roots);
}
