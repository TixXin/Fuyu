export function createScreenGuard(apply: (on: boolean) => Promise<void>) {
  let holds = 0;
  let enabled = true;
  let wanted = false;
  let settled: Promise<void> = Promise.resolve();

  const sync = () => {
    const next = enabled && holds > 0;
    if (next === wanted) return settled;
    wanted = next;
    settled = settled.then(() => apply(next)).catch(() => undefined);
    return settled;
  };

  return {
    hold(): { ready: Promise<void>; release: () => void } {
      holds += 1;
      let held = true;
      return {
        ready: sync(),
        release() {
          if (!held) return;
          held = false;
          holds -= 1;
          void sync();
        },
      };
    },
    setEnabled(on: boolean) {
      enabled = on;
      void sync();
    },
  };
}
