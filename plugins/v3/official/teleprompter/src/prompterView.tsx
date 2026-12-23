import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";
import {
  LINE_HEIGHT_RATIOS,
  advanceScroll,
  clamp,
  splitScriptLines,
  stagePaddingPx,
  viewportHeightPx,
  type PlaybackState,
  type PrompterScript,
  type PrompterSettings,
  type WindowPointer,
} from "./model.ts";
import { text } from "./text.ts";

interface PrompterViewProps {
  script: PrompterScript;
  settings: PrompterSettings;
  playback: PlaybackState;
  pointer?: WindowPointer;
  onTogglePlay: (progress: number) => void;
  onSyncProgress: (progress: number, playing?: boolean) => void;
  onReset: () => void;
  onStepSpeed: (direction: -1 | 1) => void;
  onStepFont: (direction: -1 | 1) => void;
  onDistance?: (distancePx: number) => void;
}

export function PrompterView({
  script,
  settings,
  playback,
  pointer,
  onTogglePlay,
  onSyncProgress,
  onReset,
  onStepSpeed,
  onStepFont,
  onDistance,
}: PrompterViewProps) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const contentRef = useRef<HTMLDivElement | null>(null);
  const posRef = useRef(0);
  const lastSyncRef = useRef(0);
  const lastRevisionRef = useRef(-1);
  const prevPlayingRef = useRef(false);
  const [pageHovered, setPageHovered] = useState(false);
  const hovered = pageHovered || pointer === "hovering";
  const [progress, setProgress] = useState(playback.progress);
  const [countdown, setCountdown] = useState(0);

  const height = viewportHeightPx(settings);
  const lineHeight = LINE_HEIGHT_RATIOS[settings.lineHeight];
  const padding = stagePaddingPx(height);
  const lines = splitScriptLines(script.body);
  const ended = !playback.playing && progress >= 0.999;

  useEffect(() => {
    if (pointer === "outside") setPageHovered(false);
  }, [pointer]);

  const readMaxScroll = useCallback(() => {
    const el = scrollRef.current;
    if (!el) return 0;
    return Math.max(0, el.scrollHeight - el.clientHeight);
  }, []);

  useEffect(() => {
    const el = scrollRef.current;
    const content = contentRef.current;
    if (!el || !content || !onDistance) return;
    const observer = new ResizeObserver(() => onDistance(readMaxScroll()));
    observer.observe(el);
    observer.observe(content);
    return () => observer.disconnect();
  }, [onDistance, readMaxScroll]);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    if (lastRevisionRef.current !== playback.revision) {
      lastRevisionRef.current = playback.revision;
      const maxScroll = Math.max(0, el.scrollHeight - el.clientHeight);
      const nextPos = playback.progress * maxScroll;
      posRef.current = nextPos;
      el.scrollTop = nextPos;
      setProgress(playback.progress);
    }
  }, [playback.revision, playback.progress, script.id, height]);

  useEffect(() => {
    const started = playback.playing && !prevPlayingRef.current;
    prevPlayingRef.current = playback.playing;
    if (!playback.playing) {
      setCountdown(0);
      return;
    }
    if (started && !playback.resumed && settings.countdownSec > 0) {
      setCountdown(settings.countdownSec);
    }
  }, [playback.playing, playback.resumed, settings.countdownSec]);

  useEffect(() => {
    if (countdown <= 0 || !playback.playing) return;
    // eslint-disable-next-line fuyu/no-unmanaged-timer -- window part has no ctx timers; cleared in effect cleanup
    const timer = setTimeout(() => {
      setCountdown((prev) => Math.max(0, prev - 1));
    }, 1000);
    return () => clearTimeout(timer);
  }, [countdown, playback.playing]);

  useEffect(() => {
    if (!playback.playing || countdown > 0 || (settings.pauseOnHover && hovered)) return;
    let rafId = 0;
    let lastTime = performance.now();

    const tick = (now: number) => {
      const el = scrollRef.current;
      if (!el) return;
      const deltaMs = now - lastTime;
      lastTime = now;
      const maxScroll = Math.max(0, el.scrollHeight - el.clientHeight);
      if (Math.abs(el.scrollTop - posRef.current) > 2) {
        posRef.current = el.scrollTop;
      }
      const step = advanceScroll(posRef.current, maxScroll, settings.speed, deltaMs, settings.loop);
      posRef.current = step.positionPx;
      el.scrollTop = step.positionPx;
      setProgress(step.progress);

      if (step.reachedEnd) {
        onSyncProgress(step.progress, false);
        return;
      }
      if (now - lastSyncRef.current >= 800) {
        lastSyncRef.current = now;
        onSyncProgress(step.progress);
      }
      rafId = requestAnimationFrame(tick);
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [playback.playing, countdown, settings.pauseOnHover, hovered, settings.speed, settings.loop, onSyncProgress]);

  const handleScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    if (Math.abs(el.scrollTop - posRef.current) <= 1.5) return;
    posRef.current = el.scrollTop;
    const maxScroll = readMaxScroll();
    const nextProgress = maxScroll > 0 ? clamp(el.scrollTop / maxScroll, 0, 1) : 0;
    setProgress(nextProgress);
    const now = performance.now();
    if (now - lastSyncRef.current >= 350) {
      lastSyncRef.current = now;
      onSyncProgress(nextProgress);
    }
  };

  const handleSeek = (event: MouseEvent<HTMLDivElement>) => {
    const el = scrollRef.current;
    if (!el) return;
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = clamp((event.clientX - rect.left) / rect.width, 0, 1);
    const maxScroll = readMaxScroll();
    const nextPos = ratio * maxScroll;
    posRef.current = nextPos;
    el.scrollTop = nextPos;
    setProgress(ratio);
    onSyncProgress(ratio);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const el = scrollRef.current;
    if (event.key === " ") {
      event.preventDefault();
      onTogglePlay(progress);
    } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      if (!el) return;
      event.preventDefault();
      const delta = (event.key === "ArrowDown" ? 1 : -1) * Math.round(settings.fontSize * lineHeight);
      const maxScroll = readMaxScroll();
      const nextPos = clamp(el.scrollTop + delta, 0, maxScroll);
      posRef.current = nextPos;
      el.scrollTop = nextPos;
      const nextProgress = maxScroll > 0 ? nextPos / maxScroll : 0;
      setProgress(nextProgress);
      onSyncProgress(nextProgress);
    } else if (event.key === "[") {
      event.preventDefault();
      onStepSpeed(-1);
    } else if (event.key === "]") {
      event.preventDefault();
      onStepSpeed(1);
    } else if (event.key === "-") {
      event.preventDefault();
      onStepFont(-1);
    } else if (event.key === "=" || event.key === "+") {
      event.preventDefault();
      onStepFont(1);
    } else if (event.key === "r" || event.key === "R") {
      event.preventDefault();
      onReset();
    }
  };

  const viewportClass = [
    "fuyu-prompter__stage",
    settings.align === "left" ? "is-left" : "is-center",
    settings.mirror ? "is-mirror" : "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <div
      className={viewportClass}
      style={{ height: `${height}px` }}
      onMouseEnter={() => setPageHovered(true)}
      onMouseLeave={() => setPageHovered(false)}
      onKeyDown={handleKeyDown}
      tabIndex={0}
      role="region"
      aria-label={script.title}
    >
      {settings.showGuide && (
        <div className="fuyu-prompter__guide" aria-hidden="true">
          <span className="fuyu-prompter__guide-mark" />
          <span className="fuyu-prompter__guide-line" />
          <span className="fuyu-prompter__guide-mark is-right" />
        </div>
      )}
      <div
        ref={scrollRef}
        className="fuyu-prompter__scroll"
        onScroll={handleScroll}
        style={{
          fontSize: `${settings.fontSize}px`,
          lineHeight,
        }}
      >
        <div className="fuyu-prompter__content" ref={contentRef} style={{ paddingTop: `${padding.top}px`, paddingBottom: `${padding.bottom}px` }}>
          {lines.map((line, idx) =>
            line.trim() === "" ? (
              <div key={idx} className="fuyu-prompter__gap" aria-hidden="true" />
            ) : (
              <p key={idx} className="fuyu-prompter__line">
                {line}
              </p>
            ),
          )}
        </div>
      </div>
      {countdown > 0 && (
        <div className="fuyu-prompter__countdown" aria-live="polite">
          <span>{text.countdownLabel(countdown)}</span>
        </div>
      )}
      {playback.playing && settings.pauseOnHover && hovered && countdown === 0 && (
        <span className="fuyu-prompter__badge">{text.hoverPaused}</span>
      )}
      {ended && <span className="fuyu-prompter__badge">{text.ended}</span>}
      {settings.showProgress && (
        <div className="fuyu-prompter__progress-hit" onClick={handleSeek} role="presentation">
          <div className="fuyu-prompter__progress-track">
            <div className="fuyu-prompter__progress-fill" style={{ width: `${Math.round(progress * 100)}%` }} />
          </div>
        </div>
      )}
    </div>
  );
}
