import type { ServiceDefinition } from "../define.mjs";
import type { NowPlaying } from "../generated/rust.mjs";

export type { NowPlaying } from "../generated/rust.mjs";

export type MediaMethods = {
  nowPlaying(): NowPlaying;
  playPause(): NowPlaying;
  next(): NowPlaying;
  previous(): NowPlaying;
  seek(params: { positionMs: number }): NowPlaying;
};

export type MediaEvents = {
  changed: NowPlaying;
};

/** @since 0.3.11 */
export const mediaV1: ServiceDefinition<MediaMethods, MediaEvents, {}>;
