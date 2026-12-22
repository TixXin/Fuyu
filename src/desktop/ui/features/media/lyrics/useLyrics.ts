import { useCallback, useEffect, useRef, useState } from "react";
import { lyricsV1, type LyricsQuery } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";
import "../plugin/services";
import type { MediaState } from "../api";
import { onAppleMusicTokenChanged } from "./api";
import { trackKey, type LyricLine } from "./lrc.ts";
import {
  createLyricsLookupController,
  IDLE_LYRICS_LOOKUP_STATE,
  type LyricsLookupController,
  type LyricsLookupState,
} from "./lyricsLookup.ts";

export type LyricsSettings = { lyricsFolder: string; lyricsOnline: boolean; lyricsChinese?: boolean; lyricsAppleMusic?: boolean };

export type LyricsState = {
  lines: LyricLine[] | null;
  notFound: boolean;
  failed: boolean;
  retrying: boolean;
  searching: boolean;
  sourced: boolean;
  retry: () => void;
};

export function useLyrics(mediaState: MediaState, settings: LyricsSettings): LyricsState {
  const key = trackKey(mediaState);
  const folder = settings.lyricsFolder.trim();
  const sourced = folder !== "" || settings.lyricsOnline;
  const active = Boolean(key) && sourced;
  const [lookupState, setLookupState] = useState<LyricsLookupState>(IDLE_LYRICS_LOOKUP_STATE);
  const [sourceRevision, setSourceRevision] = useState(0);
  const controllerRef = useRef<LyricsLookupController<LyricsQuery> | null>(null);
  const { title, artist, album, durationMs, trackId, sourceApp } = mediaState;
  const appleMusic = settings.lyricsAppleMusic === true;
  const chinese = settings.lyricsOnline && settings.lyricsChinese === true;

  useEffect(() => {
    const refetch = () => {
      setLookupState(IDLE_LYRICS_LOOKUP_STATE);
      setSourceRevision((rev) => rev + 1);
    };
    const stop = windowServices.get(lyricsV1).on("changed", refetch);
    const stopToken = onAppleMusicTokenChanged(refetch);
    return () => {
      void stop();
      void stopToken.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (!active || !key || !title) {
      controllerRef.current = null;
      return;
    }
    const controller = createLyricsLookupController<LyricsQuery>({
      lookup: (query) => windowServices.get(lyricsV1).lookup(query),
      onState: setLookupState,
      onError: (error) => console.error("Failed to look up lyrics", error),
    });
    controllerRef.current = controller;
    controller.start(key, {
      title,
      artist: artist ?? "",
      album: album ?? "",
      durationMs,
      folder,
      online: settings.lyricsOnline,
      chinese,
      trackId: trackId ?? null,
      sourceApp: sourceApp ?? null,
    });
    return () => {
      controller.dispose();
      if (controllerRef.current === controller) controllerRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active, key, folder, settings.lyricsOnline, chinese, appleMusic, sourceApp, sourceRevision]);

  const retry = useCallback(() => {
    controllerRef.current?.retry();
  }, []);

  if (!active || !key || lookupState.key !== key) {
    return { lines: null, notFound: false, failed: false, retrying: false, searching: false, sourced, retry };
  }
  const { status, lines, retryAttempt, manual } = lookupState;
  return {
    lines: status === "ready" ? lines : null,
    notFound: status === "not-found",
    failed: status === "failed" || status === "retrying",
    retrying: status === "retrying",
    searching: status === "loading" && (manual || retryAttempt > 0),
    sourced,
    retry,
  };
}
