import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/types";
import { DEFAULT_MEDIA_STATE } from "../../../src/desktop/ui/features/media/mediaState";
import type { MediaState } from "../../../src/desktop/ui/features/media/api";
import { until } from "../shared/pollUntil";

const automated = new URLSearchParams(location.search).has("test");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated });

const SETTINGS: DesktopWidgetsSettings = {
  enabled: true,
  monitorKey: "0,0:1920x1080",
  locked: false,
  opacity: 84,
  widgets: [
    { id: "music", size: "m", x: 32, y: 32 },
    { id: "lyrics", size: "w", x: 32, y: 240 },
  ],
};
const PLAYING: MediaState = { ...DEFAULT_MEDIA_STATE, available: true, title: "晴天", artist: "周杰伦", album: "叶惠美", durationMs: 269_000, positionMs: 6_000, updatedAt: Date.now(), playbackStatus: "playing", canNext: true, canPrevious: true };

localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem("fuyu-settings", JSON.stringify({ ...DEFAULT_SETTINGS, islandMotion: "none", lyricsOnIsland: false }));
localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(SETTINGS));

const commands: string[] = [];
mockIPC((command) => {
  commands.push(command);
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_builtin_plugins") return [];
  if (command === "get_plugin_host_connection") return { enabled: false, port: null, token: null, generation: 0 };
  if (command === "get_desktop_widgets_status") return { supported: true, open: true, visible: true, suspended: false, monitorKey: SETTINGS.monitorKey, platform: "windows" };
  if (command === "list_desktop_widget_monitors") return [{ key: SETTINGS.monitorKey, name: "DISPLAY1", width: 1920, height: 1080, scaleFactor: 1, isPrimary: true }];
  if (command === "get_media_state") return PLAYING;
  if (command === "get_lyrics") return { source: "local", lrc: "[00:01.00]故事的小黄花\n[00:05.00]从出生那年就飘着\n[01:00.00]童年的荡秋千" };
  return null;
}, { shouldMockEvents: true });
mockWindows("desktop-widgets", "main");

const [{ DesktopWidgetsApp }, { ensureDesktopBuiltins }] = await Promise.all([
  import("../../../src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp"),
  import("../../../src/desktop/ui/windows/island/slots/desktopBuiltins"),
]);
await ensureDesktopBuiltins(SETTINGS.widgets.map((item) => item.id));

const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
await act(async () => {
  createRoot(stage).render(
    <I18nProvider>
      <DesktopWidgetsApp />
    </I18nProvider>,
  );
});

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

const card = (id: string) => stage.querySelector<HTMLElement>(`.desktop-widget-card[data-widget='${id}']`);

async function run() {
  if (!automated) {
    results.textContent = "演示：桌面上的正在播放和歌词组件。加 ?test=1 运行检查。";
    return;
  }
  try {
    await until(() => Boolean(card("music") && card("lyrics")));
    check(card("music") && card("lyrics"), "桌面放上了正在播放和歌词两个组件");
    await until(() => card("music")?.textContent?.includes("晴天"), 5000);
    check(card("music")?.textContent?.includes("晴天") && card("music")?.textContent?.includes("周杰伦"), "正在播放组件显示在放的歌名和歌手");
    await until(() => card("lyrics")?.textContent?.includes("从出生那年就飘着"), 5000);
    check(card("lyrics")?.textContent?.includes("从出生那年就飘着"), "歌词组件显示当前这句");
    check(card("lyrics")?.textContent?.includes("童年的荡秋千"), "歌词组件带出下一句");
    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}；已调用：${[...new Set(commands)].join(", ")}`;
    results.dataset.result = "failed";
  }
}

await run();
