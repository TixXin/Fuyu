import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import * as definitions from "@fuyu/plugin-services";
import { createServiceProxy, HostCallError } from "@fuyu/plugin-base/client";
// @ts-expect-error the host module is a plain ESM script without TypeScript declarations
import { desktopAllows } from "../../../packages/plugin-base/src/app/desktopShell.mjs";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { ACTIONS_ISLAND_KEY, ACTIONS_KEY } from "../../../src/desktop/ui/features/actions/storage";
import catalog from "../../../src/desktop/ui/features/builtins.json" with { type: "json" };
import { builtinWidgetIdsFromManifest } from "../../../src/desktop/ui/features/desktop-widgets/manifestCatalog";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/types";
import { DEFAULT_MEDIA_STATE } from "../../../src/desktop/ui/features/media/mediaState";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { TodosGate } from "../../../src/desktop/ui/features/todos/TodosGate";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { until } from "../shared/pollUntil";

type ServiceRequest = { service: string; method?: string; event?: string };

const automated = new URLSearchParams(location.search).has("test");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated });

const results = document.getElementById("results")!;
const stage = document.getElementById("stage")!;
const now = Date.now();
const NOT_ON_DESKTOP = new Set(["weather"]);
const widgetIds = [...builtinWidgetIdsFromManifest()].filter((id) => !NOT_ON_DESKTOP.has(id));
const settings: DesktopWidgetsSettings = {
  enabled: true,
  monitorKey: null,
  locked: false,
  opacity: 84,
  widgets: widgetIds.map((id, index) => ({ id, size: "m", x: (index % 4) * 384, y: Math.floor(index / 4) * 176 })),
};

localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem("fuyu-settings", JSON.stringify({ ...DEFAULT_SETTINGS, islandMotion: "none" }));
localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(settings));
localStorage.setItem(ACTIONS_KEY, JSON.stringify([{ id: "demo", doc: { id: "demo", title: { zh: "演示动作", en: "Demo" }, steps: [] } }]));
localStorage.setItem(ACTIONS_ISLAND_KEY, JSON.stringify({ dock: [], widget: ["demo"] }));

const media = {
  ...DEFAULT_MEDIA_STATE,
  available: true, playing: true, playbackStatus: "playing", title: "Song", artist: "Someone", album: "Album", sourceApp: "com.example.player",
  positionMs: 1000, durationMs: 200_000, canPlayPause: true, canNext: true, canPrevious: true, updatedAt: now,
};

mockIPC((command) => {
  switch (command) {
    case "get_plugin_host_connection":
      return { enabled: false, port: null, token: null, generation: 0 };
    case "list_plugin_views":
      return { views: [], status: [] };
    case "get_builtin_plugins":
      return catalog.plugins.map(({ id }) => ({ id, kind: "builtin", enabled: true, background: [], config: {} }));
    case "list_desktop_widget_monitors":
      return [];
    case "load_todos":
      return { todos: [{ id: "t1", title: "Review", completed: false, date: new Date(now).toISOString().slice(0, 10) }], dailyNotes: {}, projects: [], archived: [] };
    case "get_media_state":
      return media;
    default:
      return null;
  }
}, { shouldMockEvents: true });
mockWindows("desktop-widgets", "main");

const stopwatch = { id: "watch", kind: "stopwatch", durationMs: 0, elapsedMs: 5000, runningSince: null, alerted: false };
const meeting = { uid: "m", title: "Standup", startMs: now + 600_000, endMs: now + 1_200_000, allDay: false, location: null, meetingLink: "https://meet.example.com/a", calendar: "Work", declined: false, free: false };

const answers: Record<string, () => unknown> = {
  "calendar/v1 events": () => ({ events: [meeting], problems: [], fetchedAt: now, fromMs: now - 86_400_000, toMs: now + 86_400_000 * 7, sourceCount: 1 }),
  "calendar/v1 sources": () => ({ sources: [{ id: "s", kind: "ics", name: "Work", host: "example.com" }] }),
  "timers/v1 start": () => ({ timer: stopwatch }),
  "translator/v1 translate": () => ({ text: "你好" }),
  "media/v1 nowPlaying": () => media,
  "media/v1 playPause": () => true,
  "actions/v1 run": () => ({ ok: true }),
};

const asked = new Map<string, boolean>();
const proxy = createServiceProxy(async (method, params) => {
  const request = params as ServiceRequest;
  const name = `${request.service} ${request.method ?? request.event}`;
  if (method === "service.off") return null;
  asked.set(name, desktopAllows(method, request));
  const answer = answers[name];
  if (method === "service.on") return null;
  if (!answer) throw new HostCallError("not-ready", `${name} has no answer in this page`);
  return answer();
});
proxy.update(
  Object.values(definitions).flatMap((definition) =>
    definition && typeof definition === "object" && "name" in definition && "methods" in definition && "events" in definition
      ? [{ name: String(definition.name), plugin: "host", methods: Object.keys(definition.methods as object), events: Object.keys(definition.events as object) }]
      : [],
  ),
);
windowServices.attach(proxy);

const [{ DesktopWidgetsApp }, { ensureDesktopBuiltins }] = await Promise.all([
  import("../../../src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp"),
  import("../../../src/desktop/ui/windows/island/slots/desktopBuiltins"),
]);
await ensureDesktopBuiltins(widgetIds);

const root = createRoot(stage);
await act(async () => {
  root.render(
    <I18nProvider>
      <TodosGate>
        <DesktopWidgetsApp />
      </TodosGate>
    </I18nProvider>,
  );
});

const cardOf = (id: string) => stage.querySelector<HTMLElement>(`.desktop-widget-card[data-widget='${id}']`);
const inWidget = (element: Element) => !element.closest(".desktop-widget-card__bar, .desktop-widget-card__resize, .desktop-widget-popover");
const nameOf = (button: HTMLButtonElement) => button.getAttribute("aria-label") ?? button.title ?? button.textContent ?? "";

async function useWidget(id: string) {
  const pressed = new Set<string>();
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  for (const input of cardOf(id)?.querySelectorAll<HTMLInputElement>("input:not([type]), input[type='text']") ?? []) {
    await act(async () => {
      setValue.call(input, "hello");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
  }
  for (;;) {
    const button = [...(cardOf(id)?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])].find((item) => inWidget(item) && !pressed.has(nameOf(item)));
    if (!button || pressed.size >= 60) return pressed.size;
    pressed.add(nameOf(button));
    await act(async () => {
      button.click();
    });
  }
}

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

const EXPECTED = ["actions/v1 run", "agents/v1 usage", "calendar/v1 events", "calendar/v1 changed", "media/v1 nowPlaying", "media/v1 playPause", "timers/v1 start", "timers/v1 resume", "timers/v1 remove", "todos/v1 list", "todos/v1 changed", "translator/v1 translate"];

async function run() {
  if (!automated) return;
  try {
    await until(() => widgetIds.every((id) => cardOf(id)));
    const missing = widgetIds.filter((id) => !cardOf(id));
    check(missing.length === 0, `每个内置桌面组件都放到了桌面上${missing.length ? `，缺 ${missing.join("、")}` : ""}`);
    await until(() => asked.has("todos/v1 list") && asked.has("calendar/v1 events"));
    for (const id of widgetIds) await useWidget(id);
    await until(() => EXPECTED.every((name) => asked.has(name)));
    const unseen = EXPECTED.filter((name) => !asked.has(name));
    check(unseen.length === 0, `点遍组件后走到了它们要用的服务${unseen.length ? `，没走到 ${unseen.join("、")}；走到了 ${[...asked.keys()].sort().join("、")}` : ""}`);
    const refused = [...asked].filter(([, allowed]) => !allowed).map(([name]) => name).sort();
    check(refused.length === 0, `桌面组件用到的服务都在宿主放行的名单里${refused.length ? `，不在的有 ${refused.join("、")}` : ""}`);
    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  } finally {
    await act(async () => root.unmount());
  }
}

await run();
