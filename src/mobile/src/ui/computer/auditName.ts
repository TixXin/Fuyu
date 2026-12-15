import type { AuditEntry } from "../../core/surfaces.ts";
import type { TextKey } from "../../i18n/zh.ts";

const PLUGINS: Record<string, TextKey> = {
  "builtin:clipboard": "clipTitle",
  "builtin:media": "pcMedia",
  "builtin:system": "pcSystem",
  "builtin:timers": "pcTimers",
  "builtin:file-shelf": "pcShelf",
  "builtin:actions": "pcActions",
  "builtin:desktop": "dvTitle",
};

const PLUGIN_METHODS: Record<string, Record<string, TextKey>> = {
  "builtin:clipboard": {
    setFavorite: "auditClipFavorite",
    remove: "auditClipRemove",
  },
};

const METHODS: Record<string, TextKey> = {
  copyText: "auditCopyText",
  pasteText: "auditPasteText",
  imagePut: "auditCopyImage",
  imagePutChunk: "auditCopyImage",
  imagePutDone: "auditCopyImage",
  imagePutCancel: "auditCopyImage",
  put: "auditFilePut",
  putChunk: "auditFilePut",
  putDone: "auditFilePutDone",
  putCancel: "auditFilePutCancel",
  playPause: "auditPlayPause",
  next: "auditNext",
  previous: "auditPrevious",
  seek: "auditSeek",
  setVolume: "auditVolume",
  setBrightness: "auditBrightness",
  setMuted: "auditMuted",
  setAudioOutput: "auditOutput",
  setKeepAwake: "auditKeepAwake",
  start: "auditTimerStart",
  pause: "auditTimerPause",
  resume: "auditTimerResume",
  extend: "auditTimerExtend",
  remove: "auditTimerRemove",
  dismissRinging: "auditRinging",
  run: "auditRun",
  capture: "auditCapture",
  act: "auditAct",
  stop: "auditStop",
};

export function auditName(entry: AuditEntry, t: (key: TextKey) => string, names: ReadonlyMap<string, string> = new Map()): string {
  const owner = PLUGINS[entry.plugin];
  const method = owner ? PLUGIN_METHODS[entry.plugin]?.[entry.method] ?? METHODS[entry.method] : undefined;
  return `${owner ? t(owner) : names.get(entry.plugin) ?? entry.plugin} · ${t(method ?? "auditOther")}`;
}
