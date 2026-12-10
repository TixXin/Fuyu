export type IdleBurst = { readonly initialDelayMs: number; readonly everyMs: number; readonly animations: readonly string[] };
export type BurstAnimatable = { animationName?: string; currentTime: number | null; playState: string; onfinish: (() => void) | null; play: () => void; pause: () => void };
export type BurstTimers = { setTimeout: (callback: () => void, delay: number) => number; clearTimeout: (id: number) => void };

const NO_BURSTS: readonly IdleBurst[] = [];
const JELLY_SWIM: IdleBurst = { initialDelayMs: 8600, everyMs: 10000, animations: ["center-jelly-lift", "center-jelly-squash", "center-jelly-kick"] };
const JELLY_BLINK: IdleBurst = { initialDelayMs: 5400, everyMs: 5800, animations: ["center-jelly-blink"] };
const JELLY_IDLE_BURSTS: readonly IdleBurst[] = [JELLY_SWIM, JELLY_BLINK];
const JELLY_BLINK_BURSTS: readonly IdleBurst[] = [JELLY_BLINK];

const CENTER_BURSTS: Readonly<Record<string, readonly IdleBurst[]>> = {
  eyes: [{ initialDelayMs: 5340, everyMs: 5800, animations: ["center-eyes-blink"] }],
  bird: [
    { initialDelayMs: 1280, everyMs: 8000, animations: ["center-bird-tilt"] },
    { initialDelayMs: 4160, everyMs: 8000, animations: ["center-bird-peck"] },
    { initialDelayMs: 6400, everyMs: 8000, animations: ["center-bird-flap"] },
  ],
  cat: [
    { initialDelayMs: 2160, everyMs: 9000, animations: ["center-cat-tilt"] },
    { initialDelayMs: 5220, everyMs: 9000, animations: ["center-cat-blink"] },
    { initialDelayMs: 7560, everyMs: 9000, animations: ["center-cat-ear"] },
  ],
};

export function jellyIdleBursts(mood: string): readonly IdleBurst[] {
  if (mood === "idle") return JELLY_IDLE_BURSTS;
  return mood === "waiting" || mood === "failed" ? JELLY_BLINK_BURSTS : NO_BURSTS;
}

export function centerPatternBursts(pattern: string): readonly IdleBurst[] {
  return CENTER_BURSTS[pattern] ?? NO_BURSTS;
}

function playNamed(animations: readonly BurstAnimatable[], names: ReadonlySet<string>): number {
  let count = 0;
  for (const anim of animations) {
    if (!anim.animationName || !names.has(anim.animationName)) continue;
    anim.onfinish = () => { anim.pause(); anim.currentTime = 0; };
    anim.currentTime = 0;
    anim.play();
    count += 1;
  }
  return count;
}

export function scheduleIdleBursts({ bursts, paused, getAnimations, onMissing, timers }: {
  bursts: readonly IdleBurst[]; paused: boolean; getAnimations: () => readonly BurstAnimatable[]; onMissing?: () => readonly BurstAnimatable[]; timers?: BurstTimers;
}): () => void {
  if (paused || bursts.length === 0) return () => {};
  const host = timers ?? { setTimeout: (cb, ms) => window.setTimeout(cb, ms), clearTimeout: (id) => window.clearTimeout(id) };
  const allNames = new Set(bursts.flatMap((b) => b.animations));
  const pending = new Set<number>();
  let stopped = false;
  for (const burst of bursts) {
    const names = new Set(burst.animations);
    const step = (delay: number) => {
      const id = host.setTimeout(() => {
        pending.delete(id);
        if (stopped) return;
        if (playNamed(getAnimations(), names) === 0 && onMissing) playNamed(onMissing(), names);
        step(burst.everyMs);
      }, delay);
      pending.add(id);
    };
    step(burst.initialDelayMs);
  }
  return () => {
    stopped = true;
    for (const id of pending) host.clearTimeout(id);
    pending.clear();
    for (const anim of getAnimations()) {
      if (!anim.animationName || !allNames.has(anim.animationName)) continue;
      anim.onfinish = null;
      anim.pause();
      anim.currentTime = 0;
    }
  };
}
