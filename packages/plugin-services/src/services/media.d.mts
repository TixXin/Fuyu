import type { ServiceDefinition } from "../define.mjs";
import type { MediaSessions, NowPlaying } from "../generated/rust.mjs";

export type { MediaSessionSummary, MediaSessions, NowPlaying } from "../generated/rust.mjs";

export type MediaSessionParams = {
  /** Optional target media session id (from `sessions()` or `nowPlaying().sessions`); omits to control the active session. */
  sessionId?: string;
};

export type MediaNowPlayingParams = MediaSessionParams & {
  /** Whether to include `coverDataUrl` (default `true`; pass `false` to skip album artwork data). */
  includeCover?: boolean;
};

export type MediaMethods = {
  nowPlaying(params?: MediaNowPlayingParams | undefined): NowPlaying;
  /** List active media player sessions and the currently active session id. @since 0.3.18-beta.1 */
  sessions(): MediaSessions;
  playPause(params?: MediaSessionParams | undefined): NowPlaying;
  next(params?: MediaSessionParams | undefined): NowPlaying;
  previous(params?: MediaSessionParams | undefined): NowPlaying;
  seek(params: { positionMs: number; sessionId?: string }): NowPlaying;
};

export type MediaEvents = {
  changed: NowPlaying;
};

/** @since 0.3.11 */
export const mediaV1: ServiceDefinition<MediaMethods, MediaEvents, {}>;
