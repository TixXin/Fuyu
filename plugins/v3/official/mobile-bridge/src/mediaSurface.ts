import type { NowPlaying } from "@fuyu/plugin-services";
import { integer } from "./model.ts";
import type { BuiltinSurface } from "./surfaces.ts";

export const MEDIA_OWNER = "builtin:media";
export const MEDIA_SURFACE = "media";

export interface MediaClient {
  nowPlaying(): Promise<NowPlaying>;
  playPause(): Promise<NowPlaying>;
  next(): Promise<NowPlaying>;
  previous(): Promise<NowPlaying>;
  seek(params: { positionMs: number }): Promise<NowPlaying>;
  on(event: "changed", listener: (data: NowPlaying) => void): () => unknown;
}

export function phoneTrack(track: NowPlaying) {
  const { available, playing, title, artist, album, sourceApp, positionMs, durationMs, canSeek, canNext, canPrevious, updatedAt } = track;
  return { available, playing, title, artist, album, sourceApp, positionMs, durationMs, canSeek, canNext, canPrevious, updatedAt };
}

export function mediaSurface(media: MediaClient): BuiltinSurface {
  const step = (run: () => Promise<NowPlaying>) => async () => phoneTrack(await run());
  return {
    plugin: MEDIA_OWNER,
    surface: MEDIA_SURFACE,
    title: { "zh-CN": "正在播放", en: "Now playing" },
    card: null,
    events: ["changed"],
    methods: {
      nowPlaying: { level: "read", run: step(() => media.nowPlaying()) },
      playPause: { level: "write", bucket: "discrete", run: step(() => media.playPause()) },
      next: { level: "write", bucket: "discrete", run: step(() => media.next()) },
      previous: { level: "write", bucket: "discrete", run: step(() => media.previous()) },
      seek: {
        level: "write",
        bucket: "continuous",
        run: async (params) => phoneTrack(await media.seek({ positionMs: integer(params, "positionMs", 0, 86_400_000) as number })),
      },
    },
  };
}
