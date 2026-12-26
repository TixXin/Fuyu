import { basename } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { fileShelfV1, messagesV1 } from "@fuyu/plugin-services";
import { readConfig, saveConfig } from "./configFile.ts";
import { DriveMonitor } from "./driveMonitor.ts";
import { defaultCommandRunner, ejectExternalDrive, listExternalDrives, stopChildren, type ActiveChildren, type EjectResult } from "./drives.ts";
import { registerClientHandlers } from "./hostHandlers.ts";
import { bindLocale, currentLocale } from "./locale.ts";
import { openWithSystem } from "./openLocal.ts";
import { isInsideRoot, listDirectory } from "./ops.ts";
import { watchStoragePresence } from "./presence.ts";
import { PromptQueue } from "./promptQueue.ts";
import { DrivePromptTracker } from "./prompts.ts";
import { deviceOf, systemDriveCheck, type DriveCheck } from "./sameDrive.ts";
import { createScanLoop } from "./scanLoop.ts";
import { promptAnswer, textFor } from "./text.ts";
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
const PROMPT_DURATION_MS = 15_000;
const ANSWER_WITHIN_MS = 5000;
const RETRY_MS = 8000;
const MAX_RETRIES = 3;

type IslandApi = { island?: { open?: (page?: string) => Promise<void> | void } };

export interface HostDeps {
  platform?: string;
  listDrives?: () => Promise<ExternalDrive[] | null>;
  ejectDrive?: (drive: ExternalDrive) => Promise<EjectResult>;
  checkDrive?: DriveCheck;
  watchDrives?: (onChange: () => void, onLost?: () => void) => () => void;
  readVolumeNames?: () => string[];
  openPath?: (targetPath: string, reveal: boolean) => void;
  now?: () => number;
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
  const activeChildren: ActiveChildren = new Set();
  const runCmd = (cmd: string, args: readonly string[], timeoutMs: number) =>
    defaultCommandRunner(cmd, args, timeoutMs, schedule, activeChildren);
  const fetchDrives = deps.listDrives ?? (() => listExternalDrives(platform, runCmd));
  const doEject = deps.ejectDrive ?? ((drive: ExternalDrive) => ejectExternalDrive(drive, platform, runCmd));
  const checkDrive = deps.checkDrive ?? systemDriveCheck(platform, runCmd);
  const openLocal = deps.openPath ?? ((targetPath: string, reveal: boolean) => openWithSystem(targetPath, platform, reveal));

  const dataDir = ctx.dataDir;
  let config = readConfig(dataDir);
  let drives: ExternalDrive[] = [];
  let devices = new Map<string, number | null>();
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
  let retries = 0;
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
    const show = (path: string) => {
      const listed = listDirectory(drive, path, config, platform);
      currentPath = listed.currentPath;
      canGoUp = listed.canGoUp;
      breadcrumbs = listed.breadcrumbs;
      entries = listed.entries;
    };
    try {
      show(target);
      return;
    } catch {
      notice = textFor(currentLocale()).cannotRead(target === drive.root ? drive.name : basename(target));
    }
    try {
      show(drive.root);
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

  const prompts = new PromptQueue({
    schedule,
    cardMs: PROMPT_DURATION_MS,
    show: (drive) => {
      tracker.activate(drive, now());
      publish();
      void sendInsertPrompt(drive);
    },
  });

  const answerSoon = async (work: Promise<unknown>): Promise<ExternalStorageState> => {
    let cancel = () => {};
    const waited = new Promise<void>((resolve) => (cancel = schedule(resolve, ANSWER_WITHIN_MS)));
    await Promise.race([work, waited]).finally(() => cancel());
    return snapshot();
  };

  async function scanOnce(): Promise<void> {
    const nextDrives = await fetchDrives();
    if (disposed) return;
    if (!nextDrives) {
      if (!initialized && retries < MAX_RETRIES) {
        retries += 1;
        schedule(() => void scanDrives(), RETRY_MS);
      }
      return;
    }
    const nextDevices = new Map(nextDrives.map((drive) => [drive.id, deviceOf(drive.root)]));
    const kept = clipboard?.driveId;
    if (kept !== undefined && (!nextDevices.has(kept) || nextDevices.get(kept) !== devices.get(kept))) clipboard = null;
    drives = nextDrives;
    devices = nextDevices;
    const sync = tracker.sync(drives, { initial: !initialized, promptOnInsert: config.promptOnInsert, now: now() });
    initialized = true;
    for (const id of sync.removedIds) {
      cancelSnooze(id);
      prompts.finish(id);
    }
    loadCurrentEntries();
    publish();
    prompts.push(sync.toPrompt);
  }

  const scanDrives = createScanLoop(scanOnce, () => disposed);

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
      prompts.finish(id);
      return snapshot();
    }
    if (answer === "snooze") {
      const cancel = schedule(() => {
        snoozeTimers.delete(id);
        const due = tracker.dueSnooze(id, drives, { promptOnInsert: config.promptOnInsert, now: now() });
        if (due) prompts.push([due]);
      }, snoozeMs);
      snoozeTimers.set(id, cancel);
    }
    publish();
    prompts.finish(id);
    return snapshot();
  }

  const offAction = messages.on("action", (event) => {
    if (event.pluginId !== name && event.source !== name) return;
    const pending = tracker.pending();
    if (!pending) return;
    const answer = promptAnswer(event.action);
    if (answer) void respondPrompt(pending.driveId, answer);
  });

  const monitor = new DriveMonitor({
    platform,
    schedule,
    every: (fn, ms) => ctx.setInterval(fn, ms),
    startWatch: (onChange, onLost) =>
      deps.watchDrives ? deps.watchDrives(onChange, onLost) : startDriveWatcher(platform, onChange, schedule, onLost),
    scan: (polled) => void scanDrives(polled),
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
    prompts.dispose();
    for (const id of [...snoozeTimers.keys()]) cancelSnooze(id);
    stopChildren(activeChildren);
  };

  const effectHost = ctx as unknown as { effect?: (fn: () => () => void) => void; on?: (event: string, fn: () => void) => void };
  if (typeof effectHost.effect === "function") effectHost.effect(() => cleanup);
  else effectHost.on?.("dispose", cleanup);

  const requireSameDrive = async (drive: ExternalDrive) => {
    const device = devices.get(drive.id) ?? null;
    if (device !== null && deviceOf(drive.root) === device && (await checkDrive(drive))) return;
    void scanDrives();
    throw new Error("drive-changed");
  };

  const runOp = async (fn: () => Promise<void> | void) => {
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
  };

  const runEject = async (target: ExternalDrive) => {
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
  };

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
    requireSameDrive,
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
    ensureInitialized: async () => { if (!initialized) await answerSoon(scanDrives()); },
    scanDrives: () => answerSoon(scanDrives()),
    snapshot,
    reloadAndPublish: () => { loadCurrentEntries(); publish(); return snapshot(); },
    wrapOp: async (fn) => (busy ? snapshot() : answerSoon(runOp(fn))),
    openLocal,
    dragPaths: (paths) => shelf!.drag({ paths }),
    addShelfPaths: async (paths) => { await shelf!.add({ paths }); },
    ejectDrive: async (id) => {
      const target = drives.find((d) => d.id === (id || activeDriveId));
      return target && !ejectingDriveId ? answerSoon(runEject(target)) : snapshot();
    },
    respondPrompt,
  });

  ctx.commands.register("open", () => openIslandPage(), { title: { "zh-CN": "打开外部存储", en: "Open External storage" } });
  syncMonitor();
}
