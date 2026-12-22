import { act } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { MEDIA_SESSION_CHANGED_EVENT, type MediaState } from "../../../src/desktop/ui/features/media/api";
import { DEFAULT_MEDIA_STATE } from "../../../src/desktop/ui/features/media/mediaState";
import { useMediaState } from "../../../src/desktop/ui/features/media/useMediaState";
import { until } from "../shared/pollUntil";

const PRIORITY_KEY = "fuyu-music-sources";
const LAST_PLAYED_KEY = "fuyu-music-last-played";

export async function runMediaStateChecks(check: (condition: unknown, label: string) => void) {
  let sessions: MediaState["sessions"] = [];
  let reading: "ok" | "failed" = "ok";
  let reply: Partial<MediaState> = {};
  const targets: Array<string | null> = [];
  const session = (id: string, playing = false) => ({ id, label: id.toUpperCase(), playing });
  const answer = (target: string | null): MediaState => {
    const chosen = sessions.find((item) => item.id === target) ?? sessions[0];
    return {
      ...DEFAULT_MEDIA_STATE,
      available: Boolean(chosen),
      title: chosen ? `song of ${chosen.id}` : null,
      sourceApp: chosen?.id ?? null,
      activeSessionId: chosen?.id ?? null,
      playbackStatus: chosen ? (chosen.playing ? "playing" : "paused") : "unavailable",
      audioActive: chosen?.playing ?? false,
      canPlayPause: true,
      sessions,
      ...reply,
    };
  };
  mockIPC((command, payload) => {
    const target = (payload as { target?: string } | undefined)?.target ?? null;
    if (command === "get_media_state") {
      targets.push(target);
      if (reading === "failed") throw new Error("read failed");
      return answer(target);
    }
    if (command === "media_play_pause") {
      reply = { canPlayPause: false, canNext: false, canPrevious: false, playbackStatus: "playing", audioActive: true };
      return answer(target);
    }
    return null;
  }, { shouldMockEvents: true });

  const stored = [PRIORITY_KEY, LAST_PLAYED_KEY].map((key) => [key, localStorage.getItem(key)] as const);
  localStorage.removeItem(LAST_PLAYED_KEY);
  localStorage.setItem(PRIORITY_KEY, JSON.stringify(["a", "b"].map((id) => ({ id, label: id.toUpperCase(), lastSeen: Date.now() }))));

  let media!: ReturnType<typeof useMediaState>;
  function Probe() {
    media = useMediaState(true);
    return null;
  }
  async function open() {
    const host = document.body.appendChild(document.createElement("div"));
    const root = createRoot(host);
    await act(async () => root.render(<I18nProvider><Probe /></I18nProvider>));
    return async () => {
      await act(async () => root.unmount());
      host.remove();
    };
  }
  const shows = (id: string | null) => until(() => media.mediaState.activeSessionId === id && targets[targets.length - 1] === id);
  async function report(next: MediaState["sessions"]) {
    sessions = next;
    const before = targets.length;
    await act(async () => { await emit(MEDIA_SESSION_CHANGED_EVENT, { kind: "playback", at: Date.now(), sessionId: null }); });
    await until(() => targets.length > before);
  }

  async function playLast(id: "a" | "b") {
    await report([session("a", id === "a"), session("b", id === "b")]);
    await shows(id);
    await report([session("a"), session("b")]);
  }

  let close = await open();
  await report([session("a"), session("b", true)]);
  check(await shows("b"), "两个播放器里正在放的那个上岛");
  await report([session("a"), session("b")]);
  check(await shows("b"), "全部暂停时停在最后放的那个");

  await report([]);
  await until(() => media.mediaState.sessions.length === 0);
  await report([session("b")]);
  await report([session("a"), session("b")]);
  check(await shows("a"), "播放器全部退出后重开，回到按优先级挑");

  await playLast("b");
  reading = "failed";
  await report([session("a"), session("b")]);
  await until(() => media.mediaState.sessions.length === 0);
  reading = "ok";
  await report([session("a"), session("b")]);
  check(await shows("b"), "读取失败不会忘掉最后放的播放器");

  await playLast("b");
  await close();
  close = await open();
  await report([session("a"), session("b")]);
  check(await shows("b"), "另一个窗口里也认同一个最后放的播放器");

  await report([session("a", true), session("b")]);
  check(await until(() => media.mediaState.playbackStatus === "playing"), "开始播放后显示播放中");
  await act(async () => { await media.runMediaCommand("media_play_pause"); });
  check(media.mediaState.playbackStatus === "playing" && media.mediaState.canPlayPause === false, "后端拒绝控制时不显示成已暂停");

  await close();
  for (const [key, value] of stored) {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  }
}
