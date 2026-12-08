import { useEffect, useRef, useState } from "react";
import { Copy, Film, FolderOpen, Pause, Play, Save, Trash2, X } from "lucide-react";
import { useTranslation } from "../../i18n";
import { readRecordingPreview, setRecordingPreviewRect } from "./api";
import { formatTrimTime, isGifPath, normalizeTrimRange } from "./recordingTrim.ts";
import type { RecordingNoticeState } from "./useRecording";
import "./RecordingPreviewCard.css";

export function RecordingPreviewCard({ recording }: { recording: RecordingNoticeState }) {
  const t = useTranslation().screenshot.recording;
  const summary = recording.finished?.summary ?? null;
  const open = recording.previewOpen && summary !== null;
  const cardRef = useRef<HTMLDivElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [duration, setDuration] = useState(0);
  const [currentTime, setCurrentTime] = useState(0);
  const [startSec, setStartSec] = useState(0);
  const [endSec, setEndSec] = useState(0);

  const sourcePath = summary?.path ?? "";
  const isGif = isGifPath(sourcePath);
  const effectiveDuration = duration > 0 ? duration : summary?.seconds ?? 0;

  useEffect(() => {
    if (!open || !summary) return;
    const baseDuration = Math.max(0, summary.seconds);
    setDuration(baseDuration);
    setCurrentTime(0);
    setStartSec(0);
    setEndSec(baseDuration);
    setPlaying(false);
  }, [open, summary]);

  useEffect(() => {
    if (!open || !sourcePath) {
      setPreviewUrl(null);
      return;
    }
    let cancelled = false;
    let objectUrl: string | null = null;
    setLoading(true);
    void readRecordingPreview(sourcePath)
      .then((buffer) => {
        if (cancelled) return;
        const mime = isGifPath(sourcePath) ? "image/gif" : "video/mp4";
        const bytes = buffer instanceof Uint8Array ? buffer : new Uint8Array(buffer);
        objectUrl = URL.createObjectURL(new Blob([bytes], { type: mime }));
        setPreviewUrl(objectUrl);
      })
      .catch(() => {
        if (!cancelled) setPreviewUrl(null);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
      setPreviewUrl(null);
    };
  }, [open, sourcePath]);

  useEffect(() => {
    const element = cardRef.current;
    if (!open || !element) return;
    const send = () => {
      const rect = element.getBoundingClientRect();
      void setRecordingPreviewRect({ x: rect.x, y: rect.y, width: rect.width, height: rect.height }).catch(() => undefined);
    };
    send();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(send);
    observer?.observe(element);
    return () => {
      observer?.disconnect();
      void setRecordingPreviewRect(null).catch(() => undefined);
    };
  }, [open]);

  if (!open || !summary) return null;

  const range = normalizeTrimRange(startSec, endSec, effectiveDuration);
  const clipSpan = Math.max(0, range.endSec - range.startSec);

  const updateRange = (nextStart: number, nextEnd: number) => {
    const normalized = normalizeTrimRange(nextStart, nextEnd, effectiveDuration);
    setStartSec(normalized.startSec);
    setEndSec(normalized.endSec);
    if (videoRef.current && (videoRef.current.currentTime < normalized.startSec || videoRef.current.currentTime > normalized.endSec)) {
      videoRef.current.currentTime = normalized.startSec;
      setCurrentTime(normalized.startSec);
    }
  };

  const togglePlayback = () => {
    const video = videoRef.current;
    if (!video) return;
    if (video.paused) {
      if (video.currentTime < range.startSec || video.currentTime >= range.endSec) {
        video.currentTime = range.startSec;
      }
      void video.play().catch(() => undefined);
    } else {
      video.pause();
    }
  };

  const icon = { size: 13, strokeWidth: 2, "aria-hidden": true } as const;

  return (
    <div
      ref={cardRef}
      className="recording-preview"
      role="dialog"
      aria-label={t.previewTitle}
      onClick={(event) => event.stopPropagation()}
    >
      <div className="recording-preview__head">
        <span className="recording-preview__title">{t.previewTitle}</span>
        <span className="recording-preview__meta">{t.clipDuration(formatTrimTime(clipSpan))}</span>
        <button className="recording-preview__icon-btn" type="button" aria-label={t.close} title={t.close} onClick={recording.closePreview}>
          <X {...icon} />
        </button>
      </div>

      <div className="recording-preview__stage">
        {loading ? (
          <span className="recording-preview__empty">{t.loadingPreview}</span>
        ) : previewUrl ? (
          isGif ? (
            <img className="recording-preview__media" src={previewUrl} alt={t.previewTitle} />
          ) : (
            <video
              ref={videoRef}
              className="recording-preview__media"
              src={previewUrl}
              playsInline
              onClick={togglePlayback}
              onLoadedMetadata={(event) => {
                const mediaDuration = event.currentTarget.duration;
                if (Number.isFinite(mediaDuration) && mediaDuration > 0) {
                  setDuration(mediaDuration);
                  setEndSec((current) => (current <= 0 || current > mediaDuration ? mediaDuration : current));
                }
              }}
              onPlay={() => setPlaying(true)}
              onPause={() => setPlaying(false)}
              onTimeUpdate={(event) => {
                const video = event.currentTarget;
                if (video.currentTime >= range.endSec && range.endSec > range.startSec) {
                  video.currentTime = range.startSec;
                }
                setCurrentTime(video.currentTime);
              }}
            />
          )
        ) : (
          <span className="recording-preview__empty">{recording.text}</span>
        )}
      </div>

      {!isGif && effectiveDuration > 0 && (
        <div className="recording-preview__trim">
          <div className="recording-preview__row">
            <button className="recording-preview__chip" type="button" aria-label={playing ? t.pause : t.play} onClick={togglePlayback}>
              {playing ? <Pause {...icon} /> : <Play {...icon} />}
            </button>
            <span className="recording-preview__clock">{formatTrimTime(currentTime)}</span>
            <button className="recording-preview__chip" type="button" onClick={() => updateRange(currentTime, range.endSec)}>
              {t.setStart}
            </button>
            <button className="recording-preview__chip" type="button" onClick={() => updateRange(range.startSec, currentTime)}>
              {t.setEnd}
            </button>
          </div>
          <label className="recording-preview__slider-row">
            <span className="recording-preview__label">{t.startPoint}</span>
            <input
              className="recording-preview__range"
              type="range"
              aria-label={t.startPoint}
              min={0}
              max={effectiveDuration}
              step={0.1}
              value={range.startSec}
              onChange={(event) => updateRange(Number(event.currentTarget.value), range.endSec)}
            />
            <span className="recording-preview__value">{formatTrimTime(range.startSec)}</span>
          </label>
          <label className="recording-preview__slider-row">
            <span className="recording-preview__label">{t.endPoint}</span>
            <input
              className="recording-preview__range"
              type="range"
              aria-label={t.endPoint}
              min={0}
              max={effectiveDuration}
              step={0.1}
              value={range.endSec}
              onChange={(event) => updateRange(range.startSec, Number(event.currentTarget.value))}
            />
            <span className="recording-preview__value">{formatTrimTime(range.endSec)}</span>
          </label>
        </div>
      )}

      <div className="recording-preview__actions">
        <button className="recording-preview__btn" type="button" disabled={recording.busy} onClick={recording.copy}>
          <Copy {...icon} />
          <span>{t.copyFile}</span>
        </button>
        {!isGif && (
          <button
            className="recording-preview__btn recording-preview__btn--primary"
            type="button"
            disabled={recording.busy}
            onClick={() => void recording.exportMp4(range.startSec, range.endSec, effectiveDuration)}
          >
            <Save {...icon} />
            <span>{t.saveMp4}</span>
          </button>
        )}
        <button
          className="recording-preview__btn"
          type="button"
          disabled={recording.busy}
          onClick={() => void recording.exportGif(range.startSec, range.endSec, effectiveDuration)}
        >
          <Film {...icon} />
          <span>{t.exportGif}</span>
        </button>
        <button className="recording-preview__icon-btn" type="button" aria-label={t.reveal} title={t.reveal} disabled={recording.busy} onClick={recording.reveal}>
          <FolderOpen {...icon} />
        </button>
        <button className="recording-preview__icon-btn recording-preview__icon-btn--danger" type="button" aria-label={t.discard} title={t.discard} disabled={recording.busy} onClick={() => void recording.discard()}>
          <Trash2 {...icon} />
        </button>
      </div>
    </div>
  );
}
