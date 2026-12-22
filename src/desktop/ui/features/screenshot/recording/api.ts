import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

export const RECORDING_STATE_EVENT = "recording-state";
export const RECORDING_FINISHED_EVENT = "recording-finished";

export type RecordingRequest = {
  x: number;
  y: number;
  width: number;
  height: number;
  folderName: string;
  fps?: number;
  systemAudio?: boolean;
  microphone?: boolean;
  ownWindows?: boolean;
};

export type RecordingSummary = {
  path: string;
  width: number;
  height: number;
  seconds: number;
  frames: number;
  repeats: number;
  dropped: number;
  hardware: boolean;
  systemAudio: boolean;
  microphone: boolean;
  stopped?: RecordingEarlyStop | null;
};

export type RecordingEarlyStop = "diskFull" | "displayChanged";

export type RecordingState = {
  phase: "idle" | "countdown" | "recording";
  countdown: number;
  paused: boolean;
  elapsedMs: number;
  sinceMs: number;
  microphoneMissing?: boolean;
};

export type RecordingFinished = { summary: RecordingSummary | null; error: unknown };

export type RecordingExportRequest = {
  sourcePath: string;
  startSec: number;
  endSec: number;
  durationSec: number;
  destinationPath?: string;
};

export type RecordingExportResult = {
  path: string;
  reusedSource: boolean;
  seconds: number;
};

export type RecordingPreviewRect = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export function startRecording(request: RecordingRequest) {
  return invoke<string>("screen_recording_start", { request });
}

export function pauseRecording(paused: boolean) {
  return invoke<void>("screen_recording_pause", { paused });
}

export function stopRecording() {
  return invoke<RecordingSummary | null>("screen_recording_stop");
}

export function getRecordingStatus() {
  return invoke<RecordingState>("screen_recording_status");
}

export function copyRecordingFile(path: string) {
  return invoke<void>("screen_recording_copy_file", { path });
}

export function readRecordingPreview(path: string) {
  return invoke<ArrayBuffer>("screen_recording_read_preview", { path });
}

export function exportRecordingMp4(request: RecordingExportRequest) {
  return invoke<RecordingExportResult>("screen_recording_export_mp4", { request });
}

export function exportRecordingGif(request: RecordingExportRequest) {
  return invoke<RecordingExportResult>("screen_recording_export_gif", { request });
}

export function discardRecording(path: string) {
  return invoke<number>("screen_recording_discard", { path });
}

export function setRecordingPreviewRect(rect: RecordingPreviewRect | null) {
  return invoke<void>("set_island_overflow_rect", { rect });
}

export function listenRecordingState(handler: EventCallback<RecordingState>) {
  return listen<RecordingState>(RECORDING_STATE_EVENT, handler);
}

export function listenRecordingFinished(handler: EventCallback<RecordingFinished>) {
  return listen<RecordingFinished>(RECORDING_FINISHED_EVENT, handler);
}

export function revealRecording(path: string) {
  return revealItemInDir(path);
}
