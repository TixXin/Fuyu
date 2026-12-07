import { Copy, FolderOpen, Inbox, Pause, Play, Scissors, Square, X } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "../../i18n";
import { isStopGuarded, RECORDING_STOP_GUARD_MS, shouldStartStopGuard } from "./recordingStopGuard.ts";
import type { RecordingNoticeState } from "./useRecording";
import "./ScreenshotNotice.css";
import "./RecordingNotice.css";

export function RecordingNotice({ recording }: { recording: RecordingNoticeState }) {
  const { live } = recording;
  if (!recording.shown) return null;
  const dot = live ? `recording-notice__dot${live.paused || live.phase === "countdown" ? " recording-notice__dot--still" : " recording-notice__dot--live"}` : null;
  return (
    <span className="screenshot-notice recording-notice" role="status" onPointerEnter={recording.hold} onPointerLeave={live ? undefined : recording.release}>
      {dot && <span className={dot} aria-hidden="true" />}
      <span className="screenshot-notice__text recording-notice__text">{recording.text}</span>
    </span>
  );
}

function Action({
  label,
  guarded = false,
  onClick,
  children,
}: {
  label: string;
  guarded?: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      className={guarded ? "screenshot-notice__action screenshot-notice__action--guarded" : "screenshot-notice__action"}
      type="button"
      aria-label={label}
      aria-disabled={guarded ? "true" : undefined}
      data-stop-guarded={guarded ? "true" : undefined}
      title={label}
      onClick={(event) => {
        event.stopPropagation();
        onClick();
      }}
    >
      {children}
    </button>
  );
}

function useStopGuard(active: boolean) {
  const prevActiveRef = useRef(false);
  const shownAtRef = useRef<number | null>(active ? Date.now() : null);
  const [guarded, setGuarded] = useState(active);

  useEffect(() => {
    const wasActive = prevActiveRef.current;
    prevActiveRef.current = active;
    if (!active) {
      shownAtRef.current = null;
      setGuarded(false);
      return;
    }
    if (!shouldStartStopGuard(wasActive, active)) return;
    shownAtRef.current = Date.now();
    setGuarded(true);
    const timer = window.setTimeout(() => setGuarded(false), RECORDING_STOP_GUARD_MS);
    return () => window.clearTimeout(timer);
  }, [active]);

  const isGuardedNow = () => isStopGuarded(shownAtRef.current, Date.now());
  return { guarded, isGuardedNow };
}

export function RecordingNoticeActions({ recording }: { recording: RecordingNoticeState }) {
  const t = useTranslation().screenshot.recording;
  const { live, finished } = recording;
  const stopVisible = Boolean(live && live.phase !== "countdown");
  const stopGuard = useStopGuard(stopVisible);
  const icon = { size: 13, strokeWidth: 2, "aria-hidden": true } as const;
  if (live?.phase === "countdown") {
    return (
      <span className="screenshot-notice__actions">
        <Action label={t.cancel} onClick={recording.stop}><X {...icon} /></Action>
      </span>
    );
  }
  if (live) {
    return (
      <span className="screenshot-notice__actions">
        <Action label={live.paused ? t.resume : t.pause} onClick={recording.togglePause}>
          {live.paused ? <Play {...icon} /> : <Pause {...icon} />}
        </Action>
        <Action
          label={t.stop}
          guarded={stopGuard.guarded}
          onClick={() => {
            if (stopGuard.isGuardedNow()) return;
            recording.stop();
          }}
        >
          <Square {...icon} />
        </Action>
      </span>
    );
  }
  if (!finished) return null;
  return (
    <span className="screenshot-notice__actions" onPointerEnter={recording.hold} onPointerLeave={recording.release}>
      {finished.summary && <Action label={t.copyFile} onClick={recording.copy}><Copy {...icon} /></Action>}
      {finished.summary && <Action label={t.preview} onClick={recording.openPreview}><Scissors {...icon} /></Action>}
      {finished.summary && <Action label={t.reveal} onClick={recording.reveal}><FolderOpen {...icon} /></Action>}
      {finished.summary && <Action label={t.shelve} onClick={recording.shelve}><Inbox {...icon} /></Action>}
      <Action label={t.close} onClick={recording.dismiss}><X {...icon} /></Action>
    </span>
  );
}
