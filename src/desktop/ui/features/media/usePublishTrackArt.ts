import { useEffect } from "react";
import { setTrackArt } from "../../lib/now-playing/trackArt";
import type { MediaState } from "./api";
import { useMediaSource } from "./useMediaSource.ts";

export function usePublishTrackArt(state: MediaState, enabled: boolean) {
  const { label, icon } = useMediaSource(state, enabled);
  const cover = enabled ? state.thumbnail : null;

  useEffect(() => {
    setTrackArt(enabled ? { cover, sourceLabel: label, sourceIcon: icon } : null);
  }, [enabled, cover, label, icon]);

  useEffect(() => () => setTrackArt(null), []);
}
