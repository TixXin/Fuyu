export const CLOCK_SLACK_MS = 2000;

export function createTimerClock({ wall = () => Date.now(), steady = () => performance.now() } = {}) {
  const anchors = new Map();

  function anchorOf(timer, now, at) {
    const known = anchors.get(timer.id);
    if (known && known.shown === timer.runningSince) return known;
    const since = Math.min(timer.runningSince, now);
    const anchor = { since, steady: at - (now - since), shown: timer.runningSince };
    anchors.set(timer.id, anchor);
    return anchor;
  }

  return {
    settle(timers) {
      const now = wall();
      const at = steady();
      let moved = false;
      const next = timers.map((timer) => {
        if (timer.runningSince === null) {
          anchors.delete(timer.id);
          return timer;
        }
        const anchor = anchorOf(timer, now, at);
        const since = Math.min(anchor.since, now - Math.round(at - anchor.steady));
        if (Math.abs(since - timer.runningSince) <= CLOCK_SLACK_MS) return timer;
        anchor.shown = since;
        moved = true;
        return { ...timer, runningSince: since };
      });
      for (const id of anchors.keys()) {
        if (!timers.some((timer) => timer.id === id)) anchors.delete(id);
      }
      return { now, timers: moved ? next : timers };
    },
  };
}
