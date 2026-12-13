import { invoke } from "@tauri-apps/api/core";
import { emitTo, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { listenIslandEntry, openIslandEntry } from "../../../lib/island-entry/api.ts";
import type { TaskbarLyricsContent, TaskbarLyricsIdle } from "../../../lib/settings/lyricsSettings";
import type { MediaState } from "../api";
import type { LyricLine } from "../lyrics/lrc";
import type { KaraokeOptions } from "../lyrics/useCurrentLyric";

export const TASKBAR_LYRICS_WINDOW = "taskbar-lyrics";
const REQUEST_EVENT = "taskbar-lyrics-request";
const ALIGN_EVENT = "taskbar-lyrics-align";
const OPEN_REQUEST = "open";

export type TaskbarLyricsFeed = {
  state: MediaState;
  lines: LyricLine[] | null;
  offsetMs: number;
  karaoke: KaraokeOptions;
  content: TaskbarLyricsContent;
  idle: TaskbarLyricsIdle;
};

export type TaskbarLyricsRequest = "previous" | "play-pause" | "next" | typeof OPEN_REQUEST;

export function showTaskbarLyrics(shown: boolean) {
  return invoke<void>("show_taskbar_lyrics", { shown });
}

export function openMusicOnIsland() {
  return openIslandEntry(REQUEST_EVENT, OPEN_REQUEST);
}

export function sendTaskbarLyricsAlign(positionMs: number) {
  return emitTo(TASKBAR_LYRICS_WINDOW, ALIGN_EVENT, positionMs);
}

export function listenTaskbarLyricsAlign(handler: (positionMs: number) => void): Promise<UnlistenFn> {
  return getCurrentWebviewWindow().listen<unknown>(ALIGN_EVENT, ({ payload }) => {
    if (typeof payload === "number" && Number.isFinite(payload)) handler(payload);
  });
}

export function listenTaskbarLyricsOpen(handler: () => void): Promise<UnlistenFn> {
  return listenIslandEntry(REQUEST_EVENT, (payload) => {
    if (payload === OPEN_REQUEST) handler();
  });
}
