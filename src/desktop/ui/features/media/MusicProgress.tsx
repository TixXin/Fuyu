import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { useTranslation } from "../../i18n";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import type { MediaState } from "./api";
import { playbackPosition } from "./lyrics/lrc";
import { seekMsFromKey, seekMsFromRatio, seekMsFromWheel, WHEEL_COMMIT_MS } from "./seek";
import "./MusicProgress.css";

const TICK_MS = 500;

const clock = (ms: number) => {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
};

export function MusicProgress({
  mediaState,
  onSeek,
  reverseWheel = false,
}: {
  mediaState: MediaState;
  onSeek?: (positionMs: number) => void;
  reverseWheel?: boolean;
}) {
  const t = useTranslation();
  const [now, setNow] = useState(() => Date.now());
  const [dragMs, setDragMs] = useState<number | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const pointerIdRef = useRef<number | null>(null);
  const dragMsRef = useRef<number | null>(null);
  const wheelSeekRef = useRef({ interactive: false, shown: 0, durationMs: 0, onSeek, reverseWheel });
  const wheelPendingRef = useRef<{ targetMs: number; timer: number } | null>(null);
  const playing = mediaState.playbackStatus === "playing";
  const interactive = Boolean(onSeek && mediaState.canSeek && mediaState.durationMs > 0);

  useEffect(() => {
    setNow(Date.now());
    if (!playing) return;
    return visibilityInterval(() => setNow(Date.now()), TICK_MS);
  }, [playing, mediaState.updatedAt]);

  const position = playbackPosition(mediaState, now);
  const shown = dragMs ?? position;
  const share = mediaState.durationMs > 0 ? Math.max(0, Math.min(1, shown / mediaState.durationMs)) : 0;

  wheelSeekRef.current = { interactive, shown, durationMs: mediaState.durationMs, onSeek, reverseWheel };

  useEffect(() => {
    if (!interactive) return;
    const element = rootRef.current;
    if (!element) return;
    const onWheel = (event: WheelEvent) => {
      const state = wheelSeekRef.current;
      if (!state.interactive) return;
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      const legacy = event as WheelEvent & { wheelDeltaX?: number; wheelDeltaY?: number };
      const pending = wheelPendingRef.current;
      const input = { deltaX: event.deltaX, deltaY: event.deltaY, deltaMode: event.deltaMode, wheelDeltaX: legacy.wheelDeltaX, wheelDeltaY: legacy.wheelDeltaY };
      const targetMs = seekMsFromWheel(pending?.targetMs ?? state.shown, state.durationMs, input, state.reverseWheel);
      if (targetMs === null) return;
      event.preventDefault();
      event.stopPropagation();
      if (pending) window.clearTimeout(pending.timer);
      const timer = window.setTimeout(() => {
        wheelPendingRef.current = null;
        if (pointerIdRef.current === null) setDragMs(null);
        wheelSeekRef.current.onSeek?.(targetMs);
      }, WHEEL_COMMIT_MS);
      wheelPendingRef.current = { targetMs, timer };
      setDragMs(targetMs);
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      element.removeEventListener("wheel", onWheel);
      const pending = wheelPendingRef.current;
      if (pending) window.clearTimeout(pending.timer);
      wheelPendingRef.current = null;
    };
  }, [interactive]);

  const positionFromClientX = (clientX: number) => {
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return shown;
    return seekMsFromRatio((clientX - rect.left) / rect.width, mediaState.durationMs);
  };

  const handlePointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (!interactive || event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    const targetMs = positionFromClientX(event.clientX);
    pointerIdRef.current = event.pointerId;
    dragMsRef.current = targetMs;
    setDragMs(targetMs);
    event.currentTarget.setPointerCapture?.(event.pointerId);
  };

  const handlePointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (!interactive || pointerIdRef.current !== event.pointerId) return;
    event.stopPropagation();
    const targetMs = positionFromClientX(event.clientX);
    dragMsRef.current = targetMs;
    setDragMs(targetMs);
  };

  const finishDrag = (event: PointerEvent<HTMLDivElement>, commit: boolean) => {
    if (pointerIdRef.current !== event.pointerId) return;
    event.stopPropagation();
    const finalMs = commit ? positionFromClientX(event.clientX) : dragMsRef.current;
    pointerIdRef.current = null;
    dragMsRef.current = null;
    setDragMs(null);
    if (event.currentTarget.hasPointerCapture?.(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    if (commit && finalMs !== null) onSeek?.(finalMs);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (!interactive) return;
    const targetMs = seekMsFromKey(shown, mediaState.durationMs, event.key);
    if (targetMs === null) return;
    event.preventDefault();
    event.stopPropagation();
    onSeek?.(targetMs);
  };

  const label = t.music.progress(clock(shown), clock(mediaState.durationMs));

  if (!interactive) {
    return (
      <div
        className="music-progress"
        role="progressbar"
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={Math.round(mediaState.durationMs / 1000)}
        aria-valuenow={Math.round(shown / 1000)}
      >
        <span className="music-progress__time">{clock(shown)}</span>
        <span className="music-progress__track" aria-hidden="true">
          <span className="music-progress__fill" style={{ transform: `scaleX(${share})` }} />
        </span>
        <span className="music-progress__time">{clock(mediaState.durationMs)}</span>
      </div>
    );
  }

  return (
    <div
      ref={rootRef}
      className={`music-progress music-progress--seekable${dragMs !== null ? " music-progress--dragging" : ""}`}
      data-wheel-seek="true"
    >
      <span className="music-progress__time">{clock(shown)}</span>
      <div
        ref={trackRef}
        className="music-progress__hit"
        role="slider"
        tabIndex={0}
        aria-label={t.music.seek}
        aria-valuemin={0}
        aria-valuemax={Math.round(mediaState.durationMs / 1000)}
        aria-valuenow={Math.round(shown / 1000)}
        aria-valuetext={label}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={(event) => finishDrag(event, true)}
        onPointerCancel={(event) => finishDrag(event, false)}
        onKeyDown={handleKeyDown}
      >
        <span className="music-progress__track" aria-hidden="true">
          <span className="music-progress__fill" style={{ transform: `scaleX(${share})` }} />
        </span>
        <span className="music-progress__thumb" style={{ left: `${share * 100}%` }} aria-hidden="true" />
      </div>
      <span className="music-progress__time">{clock(mediaState.durationMs)}</span>
    </div>
  );
}
