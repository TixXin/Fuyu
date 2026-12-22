import type { PlaybackResume, PlaybackState } from "./model.ts";

let last: (PlaybackResume & { instance: string }) | null = null;

export function notePlayback(instance: string | undefined, { activeId, playing, progress }: PlaybackState): PlaybackResume | null {
  if (!instance) return null;
  const before = last;
  last = { instance, activeId, playing, progress };
  if (!before?.activeId || before.instance === instance || (!before.playing && before.progress === 0)) return null;
  return { activeId: before.activeId, playing: before.playing, progress: before.progress };
}

export function noteProgress(progress: number, playing?: boolean): void {
  if (last) last = { ...last, progress, playing: playing ?? last.playing };
}
