import { lyricsV1, mediaV1 } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";
import { isNativeError } from "../../../i18n/nativeError";
import { getMediaState, isMediaSourceFrontmost, seekMedia, sendMediaCommand, type MediaCommand, type MediaState } from "../api";
import { getLyrics } from "../lyrics/api";
import { readSettingsText } from "../../../lib/settings/storage";
import { fromRust, nowPlayingParamsOf, seekParamsOf, serviceNowPlaying, serviceSessions, sessionParamsOf } from "../host/index.mjs";
import { getLyricsSources, lookupLyricsWithSources, subscribeLyricsSources } from "../host/lyricsSources.mjs";
import { OWNER } from "./owner.ts";

function failed(error: unknown): never {
  if (!isNativeError(error)) throw fromRust({ code: undefined, message: error instanceof Error ? error.message : String(error) });
  throw fromRust({ code: error.code, message: error.message, data: { args: error.args, detail: error.detail } });
}

function appleMusicOn() {
  try {
    return (JSON.parse(readSettingsText() ?? "{}") as { lyricsAppleMusic?: unknown }).lyricsAppleMusic === true;
  } catch {
    return false;
  }
}

async function nowPlayingOf(state: MediaState, includeCover = true) {
  const now = serviceNowPlaying(state, { includeCover });
  if (!now.sourceApp) return now;
  return { ...now, sourceFrontmost: await isMediaSourceFrontmost(now.sourceApp).catch(() => false) };
}

const command = async (name: MediaCommand, method: string, params: unknown) => {
  const { sessionId } = sessionParamsOf(params, method);
  return nowPlayingOf(await sendMediaCommand(name, sessionId).catch(failed), false);
};

windowServices.provide(mediaV1, {
  nowPlaying: async (params) => {
    const { sessionId, includeCover } = nowPlayingParamsOf(params);
    return nowPlayingOf(await getMediaState(sessionId).catch(failed), includeCover !== false);
  },
  sessions: async () => serviceSessions(await getMediaState(undefined).catch(failed)),
  playPause: (params) => command("media_play_pause", "playPause", params),
  next: (params) => command("media_next", "next", params),
  previous: (params) => command("media_previous", "previous", params),
  seek: async (params) => {
    const { positionMs, sessionId } = seekParamsOf(params);
    return nowPlayingOf(await seekMedia(positionMs, sessionId).catch(failed), false);
  },
}, { owner: OWNER });

const lyricsProvider = windowServices.provide(lyricsV1, {
  lookup: (query) => lookupLyricsWithSources(query, (normalized) => getLyrics({ ...normalized, appleMusic: appleMusicOn() }).catch(failed)),
  sources: () => ({ sources: [...getLyricsSources().sources] }),
}, { owner: OWNER });

subscribeLyricsSources(() => {
  lyricsProvider.emit("changed", {});
});
