import { useEffect, useRef, type RefObject } from "react";
import { isMacOS } from "../../lib/platform";
import { MOTION_MEDIUM_MS } from "../../lib/theme/motionTokens";
import { releaseAnimation } from "../../lib/theme/releaseAnimation";
import { repaintStage } from "./repaintStage";

const SHELL_PROPS = new Set([
  "--island-shell-width",
  "--island-shell-height",
  "--island-shell-top-corner",
  "--island-shell-bottom-corner",
]);

const REPAINT_AFTER_MS = 50;

type ShellValues = Record<string, string>;

function readShell(element: HTMLElement): ShellValues {
  const style = getComputedStyle(element);
  return Object.fromEntries([...SHELL_PROPS].map((property) => [property, style.getPropertyValue(property).trim()]));
}

function shellTransitions(element: HTMLElement): CSSTransition[] {
  if (typeof CSSTransition === "undefined") return [];
  return element.getAnimations().filter((animation): animation is CSSTransition => animation instanceof CSSTransition && SHELL_PROPS.has(animation.transitionProperty));
}

function remainingMs(animation: Animation) {
  const left = Number(animation.effect?.getComputedTiming().endTime ?? 0) - Number(animation.currentTime ?? 0);
  return Number.isFinite(left) ? Math.max(0, left) : 0;
}

function coverShellTransitions(element: HTMLElement, rest: ShellValues | null): Animation[] {
  const now = document.timeline.currentTime;
  const covers: Animation[] = [];
  for (const animation of shellTransitions(element)) {
    const effect = animation.effect;
    if (!(effect instanceof KeyframeEffect)) continue;
    const property = animation.transitionProperty;
    const keyframes = effect.getKeyframes();
    const first = keyframes[0];
    const last = keyframes[keyframes.length - 1];
    const from = first ? String(first[property]) : rest?.[property];
    const to = last ? String(last[property]) : getComputedStyle(element).getPropertyValue(property).trim();
    if (!from || !to || from === to) continue;
    const timing = effect.getTiming();
    const easing = first?.easing && first.easing !== "linear" ? first.easing : timing.easing;
    const cover = element.animate([{ [property]: from }, { [property]: to }], {
      duration: timing.duration,
      delay: timing.delay,
      easing,
      fill: "backwards",
    });
    cover.startTime = now;
    covers.push(cover);
  }
  return covers;
}

export function useShellMotionGuard(shellRef: RefObject<HTMLElement | null>, mode: string) {
  const rest = useRef<ShellValues | null>(null);
  const covers = useRef<Animation[]>([]);
  const settled = useRef(false);

  useEffect(() => {
    const element = shellRef.current;
    if (!element) return;
    let settle = 0;
    let wipe = 0;
    const land = () => {
      for (const cover of covers.current) releaseAnimation(cover);
      covers.current = [];
      for (const transition of shellTransitions(element)) transition.cancel();
      if (isMacOS) rest.current = readShell(element);
    };
    const frame = requestAnimationFrame(() => {
      if (!settled.current) {
        settled.current = true;
        if (isMacOS) rest.current = readShell(element);
        return;
      }
      if (isMacOS) {
        for (const cover of covers.current) releaseAnimation(cover);
        const next = coverShellTransitions(element, rest.current);
        covers.current = next;
        if (next.length === 0) rest.current = readShell(element);
        else {
          void Promise.all(next.map((cover) => cover.finished)).then(
            () => {
              if (covers.current === next) rest.current = readShell(element);
            },
            () => {},
          );
        }
      }
      const running = [...shellTransitions(element), ...covers.current];
      const left = Math.max(0, ...running.map(remainingMs));
      if (!isMacOS && mode === "collapsed") wipe = window.setTimeout(() => repaintStage(element), left + REPAINT_AFTER_MS);
      if (running.length > 0) settle = window.setTimeout(land, left + MOTION_MEDIUM_MS);
    });
    return () => {
      cancelAnimationFrame(frame);
      window.clearTimeout(settle);
      window.clearTimeout(wipe);
    };
  }, [shellRef, mode]);
}
