import { useCallback, useEffect, useRef, useState } from "react";
import { fileShelfV1 } from "@fuyu/plugin-services";
import { useErrorText, useTranslation } from "../../i18n";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import {
  copyRecordingFile,
  discardRecording,
  exportRecordingGif,
  exportRecordingMp4,
  getRecordingStatus,
  listenRecordingFinished,
  listenRecordingState,
  pauseRecording,
  revealRecording,
  stopRecording,
  type RecordingExportResult,
  type RecordingFinished,
  type RecordingState,
} from "./api";
import { windowServices } from "../plugin-kernel/services";
import { clockTime, elapsedOf } from "./recordingTime";
import { serviceFailed } from "./serviceErrors";

const shelf = windowServices.get(fileShelfV1);

const FINISHED_SECONDS = 8;

export function useRecording() {
  const { recording: t, shelfOff } = useTranslation().screenshot;
  const errorText = useErrorText();
  const [state, setState] = useState<RecordingState | null>(null);
  const [finished, setFinished] = useState<RecordingFinished | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [lastExport, setLastExport] = useState<RecordingExportResult | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const timer = useRef(0);
  const previewOpenRef = useRef(false);
  previewOpenRef.current = previewOpen;

  const dismiss = useCallback(() => {
    window.clearTimeout(timer.current);
    setPreviewOpen(false);
    setBusy(false);
    setLastExport(null);
    setFinished(null);
    setMessage(null);
  }, []);
  const release = useCallback(() => {
    window.clearTimeout(timer.current);
    if (previewOpenRef.current) return;
    timer.current = window.setTimeout(dismiss, FINISHED_SECONDS * 1000);
  }, [dismiss]);
  const hold = useCallback(() => window.clearTimeout(timer.current), []);

  useEffect(() => {
    let cancelled = false;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (cancelled ? stop() : stops.push(stop));
    void listenRecordingState((event) => {
      setState(event.payload);
      setNow(Date.now());
    }).then(keep);
    void listenRecordingFinished((event) => {
      setMessage(null);
      setPreviewOpen(false);
      setBusy(false);
      setLastExport(null);
      setFinished(event.payload);
      release();
    }).then(keep);
    getRecordingStatus()
      .then((current) => { if (!cancelled) setState(current); })
      .catch(() => {});
    return () => {
      cancelled = true;
      stops.forEach((stop) => stop());
      window.clearTimeout(timer.current);
    };
  }, [release]);

  const running = state?.phase === "recording" && !state.paused;
  useEffect(() => {
    if (!running) return;
    return visibilityInterval(() => setNow(Date.now()), 500);
  }, [running]);

  const report = useCallback((error: unknown) => setMessage(errorText(error)), [errorText]);
  const live = state && state.phase !== "idle" ? state : null;
  const time = clockTime(elapsedOf(live, now));
  const summary = finished?.summary ?? null;
  const activePath = lastExport?.path ?? summary?.path ?? null;

  const openPreview = useCallback(() => {
    if (!summary) return;
    hold();
    setPreviewOpen(true);
  }, [hold, summary]);

  const closePreview = useCallback(() => {
    setPreviewOpen(false);
    previewOpenRef.current = false;
    release();
  }, [release]);

  const copyFile = useCallback((path?: string) => {
    const target = path ?? activePath;
    if (!target) return;
    void copyRecordingFile(target)
      .then(() => setMessage(t.copied), report);
  }, [activePath, report, t.copied]);

  const exportMp4 = useCallback(async (startSec: number, endSec: number, durationSec: number) => {
    if (!summary) return null;
    setBusy(true);
    setMessage(t.exporting);
    try {
      const result = await exportRecordingMp4({
        sourcePath: summary.path,
        startSec,
        endSec,
        durationSec,
      });
      setLastExport(result);
      setMessage(result.reusedSource ? t.exportedReused : t.exportedTrimmed("MP4"));
      return result;
    } catch (error: unknown) {
      report(error);
      return null;
    } finally {
      setBusy(false);
    }
  }, [report, summary, t]);

  const exportGif = useCallback(async (startSec: number, endSec: number, durationSec: number) => {
    if (!summary) return null;
    setBusy(true);
    setMessage(t.exporting);
    try {
      const result = await exportRecordingGif({
        sourcePath: summary.path,
        startSec,
        endSec,
        durationSec,
      });
      setLastExport(result);
      setMessage(t.exportedTrimmed("GIF"));
      return result;
    } catch (error: unknown) {
      report(error);
      return null;
    } finally {
      setBusy(false);
    }
  }, [report, summary, t]);

  const discard = useCallback(async () => {
    if (!summary) return;
    setBusy(true);
    try {
      await discardRecording(summary.path);
      setPreviewOpen(false);
      previewOpenRef.current = false;
      setLastExport(null);
      setFinished({ summary: null, error: null });
      setMessage(t.discarded);
      release();
    } catch (error: unknown) {
      report(error);
    } finally {
      setBusy(false);
    }
  }, [release, report, summary, t.discarded]);

  let text = "";
  if (live?.phase === "countdown") text = t.countdown(live.countdown);
  else if (live) {
    text = live.paused ? t.paused(time) : t.running(time);
    if (live.microphoneMissing) text = t.withoutMicrophone(text);
  }
  else if (finished) text = message ?? (summary ? (summary.stopped ? t.savedEarly[summary.stopped] : t.saved)(clockTime(summary.seconds * 1000)) : errorText(finished.error));

  return {
    live,
    finished: live ? null : finished,
    shown: live !== null || finished !== null,
    text,
    previewOpen: !live && previewOpen && summary !== null,
    busy,
    lastExport,
    togglePause: () => live && void pauseRecording(!live.paused).catch(report),
    stop: () => void stopRecording().catch(report),
    copy: () => copyFile(),
    copyPath: copyFile,
    openPreview,
    closePreview,
    exportMp4,
    exportGif,
    discard,
    reveal: () => activePath && void revealRecording(activePath).catch(report),
    shelve: () => activePath && void shelf.add({ paths: [activePath] }).then(() => setMessage(t.shelved), (error: unknown) => setMessage(serviceFailed(error, shelfOff, errorText))),
    dismiss,
    hold,
    release,
  };
}

export type RecordingNoticeState = ReturnType<typeof useRecording>;
