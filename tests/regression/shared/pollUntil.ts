import { act } from "react";

const STEP_MS = 50;
const TIMEOUT_MS = 2000;

const step = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, STEP_MS)); });

export async function until<T>(ready: () => T, timeoutMs = TIMEOUT_MS): Promise<T> {
  const deadline = performance.now() + timeoutMs;
  let value = ready();
  while (!value && performance.now() < deadline) {
    await step();
    value = ready();
  }
  return value;
}

export function steady(read: () => string, ready: () => unknown = () => true) {
  let last: string | undefined;
  return () => {
    const now = read();
    const same = now === last;
    last = now;
    return same && Boolean(ready());
  };
}

export async function animationsFinished(target: Element | Document = document) {
  const running = () =>
    (target instanceof Document ? target.getAnimations() : target.getAnimations({ subtree: true })).filter(
      (animation) => animation.playState === "running" && animation.effect?.getComputedTiming().endTime !== Infinity,
    );
  await act(async () => { await new Promise((resolve) => requestAnimationFrame(resolve)); });
  for (let left = running(); left.length > 0; left = running()) {
    await act(async () => { await Promise.allSettled(left.map((animation) => animation.finished)); });
  }
}

export function animationsDone(target: Element | Document = document) {
  const running = target instanceof Document ? target.getAnimations() : target.getAnimations({ subtree: true });
  return running.every((animation) => animation.playState !== "running" || animation.effect?.getComputedTiming().endTime === Infinity);
}
