// eslint-disable-next-line fuyu/review-sensitive -- opens selected files in the OS file manager or default app
import { spawn, type ChildProcess } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { fileShelfV1, messagesV1 } from "@fuyu/plugin-services";
import { normalizeConfig, type ExternalStorageConfig } from "./config.ts";
import { DriveMonitor } from "./driveMonitor.ts";
import { defaultCommandRunner, ejectExternalDrive, listExternalDrives, type EjectResult } from "./drives.ts";
import { registerClientHandlers } from "./hostHandlers.ts";
import { bindLocale, currentLocale } from "./locale.ts";
import { findOwningDrive, isInsideRoot, listDirectory, openSpec } from "./ops.ts";
import { watchStoragePresence } from "./presence.ts";
import { DrivePromptTracker } from "./prompts.ts";
import { textFor } from "./text.ts";
import {
  TOPICS,
  type Breadcrumb,
  type ClipboardItem,
  type ExternalDrive,
  type ExternalStorageState,
  type PromptAnswer,
  type StorageEntry,
} from "./types.ts";
import { startDriveWatcher } from "./watcher.ts";

export const name = "@fuyu/external-storage";
export const inject = {
  clients: null,
  commands: null,
  "messages/v1": null,
  island: { required: false },
  settings: { required: false },
  "file-shelf/v1": { required: false },
};

const PAGE_ID = "@fuyu/external-storage";
const CONFIG_FILE = "config.json";
const PROMPT_DURATION_MS = 15_000;

type IslandApi = { island?: { open?: (page?: string) => Promise<void> | void } };

export interface HostDeps {
  platform?: string;
  listDrives?: () => Promise<ExternalDrive[]>;
  ejectDrive?: (drive: ExternalDrive) => Promise<EjectResult>;
  watchDrives?: (onChange: () => void, onLost?: () => void) => () => void;
  readVolumeNames?: () => string[];
  openPath?: (targetPath: string, reveal: boolean) => void;
  now?: () => number;
}

function readConfig(file: string): ExternalStorageConfig {
  try {
    return existsSync(file) ? normalizeConfig(JSON.parse(readFileSync(file, "utf8"))) : normalizeConfig(null);
  } catch {
    return normalizeConfig(null);
  }
}

let writeSeq = 0;

function saveConfig(dir: string, config: ExternalStorageConfig): void {
  mkdirSync(dir, { recursive: true });
  const file = join(dir, CONFIG_FILE);
  const temp = `${file}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    writeFileSync(temp, `${JSON.stringify(config, null, 2)}\n`, "utf8");
    renameSync(temp, file);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      void 0;
    }
    throw error;
  }
}

function spawnDetached(command: string, args: string[]): void {
  if (process.env.FUYU_EXTERNAL_STORAGE_DRY_RUN === "1") return;
  const child = spawn(command, args, { detached: true, stdio: "ignore", windowsHide: true });
  child.on("error", () => undefined);
  child.unref();
}

export function apply(ctx: Context, deps: HostDeps = {}) {
  bindLocale(ctx);
  const platform = deps.platform ?? process.platform;
  const now = deps.now ?? (() => Date.now());
  const messages = ctx.services.get(messagesV1);
  const shelf = (() => {
    try {
      return ctx.services.get(fileShelfV1);
    } catch {
      return null;
    }
  })();

  const schedule = (fn: () => void, ms: number) => {
    const cancel = ctx.setTimeout(fn, ms);
    return () => void cancel();
  };
  const activeChildren = new Set<ChildProcess>();
  const runCmd = (cmd: string, args: readonly string[], timeoutMs: number) =>
    defaultCommandRunner(cmd, args, timeoutMs, schedule, activeChildren);
  const fetchDrives = deps.listDrives ?? (() => listExternalDrives(platform, runCmd));
  const doEject = deps.ejectDrive ?? ((drive: ExternalDrive) => ejectExternalDrive(drive, platform, runCmd));
  const openLocal =
    deps.openPath ??
    ((targetPath: string, reveal: boolean) => {
      const spec = openSpec(targetPath, platform, reveal);
      if (!spec) throw new Error("unsupported");
      spawnDetached(spec.command, spec.args);
    });

  const dataDir = ctx.dataDir;
  let config = readConfig(join(dataDir, CONFIG_FILE));
  let drives: ExternalDrive[] = [];
  let activeDriveId = "";
  let currentPath = "";
  let canGoUp = false;
  let breadcrumbs: Breadcrumb[] = [];
  let entries: StorageEntry[] = [];
  let clipboard: ClipboardItem | null = null;
  let busy = false;
  let ejectingDriveId: string | null = null;
  let notice: string | null = null;
  let initialized = false;
  let disposed = false;
  let scanning = false;
  let connected = false;

  const tracker = new DrivePromptTracker();
  const snoozeTimers = new Map<string, () => void>();

  const cancelSnooze = (driveId: string) => {
    const stop = snoozeTimers.get(driveId);
    if (!stop) return;
    snoozeTimers.delete(driveId);
    stop();
  };

  const openIslandPage = () => {
    try {
      const api = (ctx as unknown as IslandApi).island;
      if (api?.open) void Promise.resolve(api.open(PAGE_ID)).catch(() => undefined);
    } catch {
      return;
    }
  };

  const activeDrive = (): ExternalDrive | null => drives.find((d) => d.id === activeDriveId) ?? drives[0] ?? null;

  const loadCurrentEntries = () => {
    const drive = activeDrive();
    if (!drive) {
      activeDriveId = "";
      currentPath = "";
      canGoUp = false;
      breadcrumbs = [];
      entries = [];
      return;
    }
    activeDriveId = drive.id;
    const target = currentPath && isInsideRoot(currentPath, drive.root, platform) ? currentPath : drive.root;
    try {
      const listed = listDirectory(drive, target, config, platform);
      currentPath = listed.currentPath;
      canGoUp = listed.canGoUp;
      breadcrumbs = listed.breadcrumbs;
      entries = listed.entries;
    } catch {
      currentPath = drive.root;
      canGoUp = false;
      breadcrumbs = [{ name: drive.name, path: drive.root }];
      entries = [];
    }
  };

  const snapshot = (): ExternalStorageState => ({
    config,
    platform,
    drives,
    activeDriveId,
    currentPath,
    canGoUp,
    breadcrumbs,
    entries,
    clipboard,
    pendingPrompt: tracker.pending(),
    busy,
    ejectingDriveId,
    canDragOut: shelf !== null,
    notice,
    updatedAt: now(),
  });

  const publish = () => {
    if (disposed) return;
    try {
      ctx.clients.publish(TOPICS.state, snapshot());
    } catch {
      return;
    }
  };

  const sendInsertPrompt = async (drive: ExternalDrive) => {
    const copy = textFor(currentLocale());
    try {
      await messages.notify({
        source: name,
        pluginId: name,
        title: copy.promptTitle(drive.name),
        body: copy.promptBody,
        durationMs: PROMPT_DURATION_MS,
        actions: [copy.promptYes, copy.promptNo, copy.promptSnooze],
      });
    } catch {
      return;
    }
  };

  async function scanDrives(): Promise<ExternalStorageState> {
    if (scanning || disposed) return snapshot();
    scanning = true;
    try {
      const nextDrives = await fetchDrives();
      if (disposed) return snapshot();
      drives = nextDrives;
      const syncResult = tracker.sync(drives, { initial: !initialized, promptOnInsert: config.promptOnInsert, now: now() });
      initialized = true;
      for (const removedId of syncResult.removedIds) cancelSnooze(removedId);
      if (clipboard && !findOwningDrive(clipboard.path, drives, platform)) clipboard = null;
      loadCurrentEntries();
      publish();
      for (const drive of syncResult.toPrompt) await sendInsertPrompt(drive);
    } finally {
      scanning = false;
    }
    return snapshot();
  }

  async function respondPrompt(driveId: string, answer: PromptAnswer): Promise<ExternalStorageState> {
    const id = driveId || tracker.pending()?.driveId || "";
    if (!id) return snapshot();
    cancelSnooze(id);
    const snoozeMs = config.snoozeMinutes * 60_000;
    tracker.respond(id, answer, { snoozeMs, now: now() });
    if (answer === "yes") {
      const drive = drives.find((d) => d.id === id);
      if (drive) {
        activeDriveId = drive.id;
        currentPath = drive.root;
        notice = null;
        loadCurrentEntries();
      }
      publish();
      openIslandPage();
      return snapshot();
    }
    if (answer === "snooze") {
      const cancel = schedule(() => {
        snoozeTimers.delete(id);
        const due = tracker.dueSnooze(id, drives, { promptOnInsert: config.promptOnInsert, now: now() });
        if (!due) return;
        publish();
        void sendInsertPrompt(due);
      }, snoozeMs);
      snoozeTimers.set(id, cancel);
    }
    publish();
    return snapshot();
  }

  const offAction = messages.on("action", (event) => {
    if (event.pluginId !== name && event.source !== name) return;
    const pending = tracker.pending();
    if (!pending) return;
    const copy = textFor(currentLocale());
    const zhCopy = textFor("zh-CN");
    const enCopy = textFor("en");
    const act = event.action;
    if (act === copy.promptYes || act === zhCopy.promptYes || act === enCopy.promptYes) void respondPrompt(pending.driveId, "yes");
    else if (act === copy.promptNo || act === zhCopy.promptNo || act === enCopy.promptNo) void respondPrompt(pending.driveId, "no");
    else if (act === copy.promptSnooze || act === zhCopy.promptSnooze || act === enCopy.promptSnooze) void respondPrompt(pending.driveId, "snooze");
  });

  const monitor = new DriveMonitor({
    platform,
    schedule,
    every: (fn, ms) => ctx.setInterval(fn, ms),
    startWatch: (onChange, onLost) =>
      deps.watchDrives ? deps.watchDrives(onChange, onLost) : startDriveWatcher(platform, onChange, schedule, onLost),
    scan: () => void scanDrives(),
    ...(deps.readVolumeNames ? { readVolumeNames: deps.readVolumeNames } : {}),
  });

  const syncMonitor = () => monitor.sync(config.promptOnInsert || connected);

  watchStoragePresence(ctx, (next) => {
    connected = next;
    syncMonitor();
  });

  const cleanup = () => {
    if (disposed) return;
    disposed = true;
    monitor.dispose();
    offAction();
    for (const id of [...snoozeTimers.keys()]) cancelSnooze(id);
    for (const child of [...activeChildren]) {
      try {
        child.stdout?.destroy();
        child.stderr?.destroy();
        child.kill();
      } catch {
        continue;
      }
    }
    activeChildren.clear();
  };

  const effectHost = ctx as unknown as { effect?: (fn: () => () => void) => void; on?: (event: string, fn: () => void) => void };
  if (typeof effectHost.effect === "function") effectHost.effect(() => cleanup);
  else effectHost.on?.("dispose", cleanup);

  registerClientHandlers(ctx, {
    platform,
    hasShelf: shelf !== null,
    getConfig: () => config,
    setConfig: (next) => {
      saveConfig(dataDir, next);
      config = next;
      syncMonitor();
    },
    getDrives: () => drives,
    getActiveDrive: activeDrive,
    getCurrentPath: () => currentPath,
    setLocation: (driveId, path) => {
      activeDriveId = driveId;
      currentPath = path;
    },
    getCanGoUp: () => canGoUp,
    getClipboard: () => clipboard,
    setClipboard: (item) => { clipboard = item; },
    setNotice: (text) => { notice = text; },
    ensureInitialized: async () => { if (!initialized) await scanDrives(); },
    scanDrives,
    snapshot,
    reloadAndPublish: () => { loadCurrentEntries(); publish(); return snapshot(); },
    wrapOp: async (fn) => {
      busy = true;
      notice = null;
      publish();
      try {
        await fn();
      } catch (error) {
        notice = textFor(currentLocale()).opError(error instanceof Error ? error.message : String(error));
      } finally {
        busy = false;
        loadCurrentEntries();
        publish();
      }
      return snapshot();
    },
    openLocal,
    dragPaths: (paths) => shelf!.drag({ paths }),
    addShelfPaths: async (paths) => { await shelf!.add({ paths }); },
    ejectDrive: async (id) => {
      const target = drives.find((d) => d.id === (id || activeDriveId));
      if (!target || ejectingDriveId) return snapshot();
      ejectingDriveId = target.id;
      notice = null;
      publish();
      try {
        const copy = textFor(currentLocale());
        const result = await doEject(target);
        if (result.ok) {
          notice = copy.ejected(target.name);
          await scanDrives();
        } else {
          notice = result.busy ? copy.ejectBusy(target.name) : copy.ejectFailed(target.name);
        }
      } finally {
        ejectingDriveId = null;
        publish();
      }
      return snapshot();
    },
    respondPrompt,
  });

  ctx.commands.register("open", () => openIslandPage(), { title: { "zh-CN": "打开外部存储", en: "Open External storage" } });
  syncMonitor();
}
