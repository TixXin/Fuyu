import { act } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/types";
import { DEFAULT_CLIPBOARD_HISTORY } from "../../../src/desktop/ui/features/clipboard/settings";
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
    { id: "clipboard-recent", size: "m", x: 560, y: 32 },
    { id: "shelf", size: "m", x: 560, y: 240 },
  ],
};
const PLAYING: MediaState = { ...DEFAULT_MEDIA_STATE, available: true, title: "晴天", artist: "周杰伦", album: "叶惠美", durationMs: 269_000, positionMs: 6_000, updatedAt: Date.now(), playbackStatus: "playing", canNext: true, canPrevious: true };

const COPIED = { id: "copied-1", kind: "text", text: "周五下午三点开会", preview: "周五下午三点开会", createdAt: Date.now(), favorite: false };
const SHELVED = { id: "shelved-1", path: "C:\\示例\\季度报告.pdf", name: "季度报告.pdf", isDir: false, size: 1024, addedAt: Date.now(), pinned: false, missing: false, unreachable: false };

localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem("fuyu-settings", JSON.stringify({ ...DEFAULT_SETTINGS, islandMotion: "none", lyricsOnIsland: false, lyricsTaskbar: true }));
localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(SETTINGS));

const commands: string[] = [];
let playing = PLAYING;
let recent = { conceal: false, items: [{ id: COPIED.id, kind: "text", preview: COPIED.preview, files: 0, copiedAt: COPIED.createdAt }] };
mockIPC((command) => {
  commands.push(command);
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_builtin_plugins") return [];
  if (command === "get_plugin_host_connection") return { enabled: false, port: null, token: null, generation: 0 };
  if (command === "get_desktop_widgets_status") return { supported: true, open: true, visible: true, suspended: false, monitorKey: SETTINGS.monitorKey, platform: "windows" };
  if (command === "list_desktop_widget_monitors") return [{ key: SETTINGS.monitorKey, name: "DISPLAY1", width: 1920, height: 1080, scaleFactor: 1, isPrimary: true }];
  if (command === "get_media_state") return playing;
  if (command === "get_clipboard_history" || command === "copy_clipboard_history_item") return { ...DEFAULT_CLIPBOARD_HISTORY, items: [COPIED] };
  if (command === "get_clipboard_recent") return recent;
  if (command === "get_file_shelf" || command === "set_file_shelf_options") return { items: [SHELVED] };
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

async function change(state: MediaState) {
  playing = state;
  await act(async () => {
    await emit("media-session-changed", { kind: "playback", at: Date.now(), sessionId: null });
  });
}

const shows = (id: string, text: string) => Boolean(card(id)?.textContent?.includes(text));
const calls = (name: string) => commands.filter((command) => command === name).length;
const settle = () => new Promise((resolve) => setTimeout(resolve, 200));

async function send(event: string, payload?: unknown) {
  await act(async () => {
    await emit(event, payload);
    await settle();
  });
}

async function run() {
  if (!automated) {
    results.textContent = "演示：桌面上的正在播放、歌词、剪贴板和中转组件。加 ?test=1 运行检查。";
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
    await change({ ...PLAYING, playbackStatus: "paused", updatedAt: Date.now() });
    await until(() => Boolean(card("music")?.querySelector("button[aria-label='播放']")), 5000);
    check(shows("lyrics", "从出生那年就飘着"), "暂停时歌词组件停在当前这句");
    await change({ ...PLAYING, positionMs: 0, updatedAt: Date.now() });
    await until(() => shows("lyrics", "故事的小黄花"), 5000);
    check(shows("lyrics", "故事的小黄花") && !shows("lyrics", "没有歌词"), "前奏时歌词组件带出第一句，不说没有歌词");
    await until(() => shows("clipboard-recent", "周五下午三点开会"), 5000);
    check(shows("clipboard-recent", "周五下午三点开会"), "剪贴板组件列出最近复制的内容");
    check(calls("get_clipboard_history") === 0, "剪贴板组件只读最近几条，不读整份历史");
    await act(async () => {
      card("clipboard-recent")?.querySelector<HTMLButtonElement>(".clipboard-widget__item")?.click();
      await settle();
    });
    check(calls("copy_clipboard_history_item") === 1, "点一条就复制它");
    const shown = recent;
    recent = { conceal: true, items: [{ ...shown.items[0], preview: "" }] };
    await send("clipboard-history-changed");
    await until(() => shows("clipboard-recent", "文字 · "), 5000);
    check(shows("clipboard-recent", "文字 · ") && !shows("clipboard-recent", "周五下午三点开会"), "开了共享屏幕时隐藏后只显示类型和时间");
    recent = shown;
    await send("clipboard-history-changed");
    await until(() => shows("clipboard-recent", "周五下午三点开会"), 5000);
    await until(() => shows("shelf", "季度报告.pdf"), 5000);
    check(shows("shelf", "季度报告.pdf"), "文件中转组件列出中转里的文件");
    await act(async () => {
      await emit("clipboard-history-shortcut");
      await emit("taskbar-lyrics-request", "open");
      await new Promise((resolve) => setTimeout(resolve, 100));
    });
    check(!commands.includes("open_desktop_widget_island_page"), "快捷键和任务栏歌词的请求不由桌面组件窗口接");
    await change({ ...PLAYING, playbackStatus: "paused", updatedAt: Date.now() });
    await until(() => Boolean(card("music")?.querySelector("button[aria-label='播放']")) && shows("lyrics", "从出生那年就飘着"), 5000);
    await send("desktop-widgets-visibility", { visible: false, occluded: true, suspended: false });
    const lookups = calls("get_lyrics");
    const reads = calls("get_clipboard_recent");
    await change({ ...PLAYING, title: "稻香", updatedAt: Date.now() });
    await send("clipboard-history-changed");
    check(calls("get_lyrics") === lookups, "桌面被盖住时换歌不查歌词");
    check(calls("get_clipboard_recent") === reads, "桌面被盖住时复制不读剪贴板");
    await send("desktop-widgets-visibility", { visible: true, occluded: false, suspended: false });
    await until(() => calls("get_lyrics") === lookups + 1 && calls("get_clipboard_recent") === reads + 1, 5000);
    check(calls("get_lyrics") === lookups + 1 && calls("get_clipboard_recent") === reads + 1, "露出来后各补读一次");
    await change({ ...PLAYING, playbackStatus: "paused", updatedAt: Date.now() });
    await until(() => Boolean(card("music")?.querySelector("button[aria-label='播放']")) && shows("lyrics", "从出生那年就飘着"), 5000);
    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}；已调用：${[...new Set(commands)].join(", ")}`;
    results.dataset.result = "failed";
  }
}

await run();
