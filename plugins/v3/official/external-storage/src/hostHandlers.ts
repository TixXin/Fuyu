import { basename, dirname } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import type { ExternalStorageConfig } from "./config.ts";
import { normalizeConfig } from "./config.ts";
import { currentLocale } from "./locale.ts";
import { deleteEntryOnDisk, findOwningDrive, isInsideRoot, pasteEntryOnDisk, renameEntryOnDisk } from "./ops.ts";
import { textFor } from "./text.ts";
import { METHODS, type ClipboardItem, type ExternalDrive, type ExternalStorageState, type PromptAnswer } from "./types.ts";

export interface HostController {
  readonly platform: string;
  readonly hasShelf: boolean;
  getConfig(): ExternalStorageConfig;
  setConfig(next: ExternalStorageConfig): void;
  getDrives(): readonly ExternalDrive[];
  requireSameDrive(drive: ExternalDrive): Promise<void>;
  getActiveDrive(): ExternalDrive | null;
  getCurrentPath(): string;
  setLocation(driveId: string, path: string): void;
  getCanGoUp(): boolean;
  getClipboard(): ClipboardItem | null;
  setClipboard(item: ClipboardItem | null): void;
  setNotice(text: string | null): void;
  ensureInitialized(): Promise<void>;
  scanDrives(): Promise<ExternalStorageState>;
  snapshot(): ExternalStorageState;
  reloadAndPublish(): ExternalStorageState;
  wrapOp(fn: () => Promise<void> | void): Promise<ExternalStorageState>;
  openLocal(targetPath: string, reveal: boolean): void;
  dragPaths(paths: string[]): Promise<{ dropped: boolean }>;
  addShelfPaths(paths: string[]): Promise<void>;
  ejectDrive(id?: string): Promise<ExternalStorageState>;
  respondPrompt(driveId: string, answer: PromptAnswer): Promise<ExternalStorageState>;
}

interface EntryParams {
  path?: string;
  driveId?: string;
  isDir?: boolean;
}

export function registerClientHandlers(ctx: Context, ctrl: HostController): void {
  const ownDrive = (params?: EntryParams): ExternalDrive => {
    const drive = findOwningDrive(String(params?.path ?? ""), ctrl.getDrives(), ctrl.platform);
    if (params?.driveId && params.driveId !== drive?.id) throw new Error("drive-changed");
    if (!drive) throw new Error("outside-drive");
    return drive;
  };

  const pick = (mode: ClipboardItem["mode"], params?: EntryParams) => {
    const copy = textFor(currentLocale());
    try {
      const path = String(params?.path ?? "");
      const name = basename(path);
      ctrl.setClipboard({ mode, driveId: ownDrive(params).id, path, name, isDir: Boolean(params?.isDir) });
      ctrl.setNotice(mode === "cut" ? copy.cutTip(name) : copy.copiedTip(name));
    } catch (error) {
      ctrl.setNotice(copy.opError((error as Error).message));
    }
    return ctrl.reloadAndPublish();
  };

  ctx.clients.handle(METHODS.getState, async () => {
    await ctrl.ensureInitialized();
    return ctrl.snapshot();
  });

  ctx.clients.handle(METHODS.setConfig, async (patch?: Partial<ExternalStorageConfig>) => {
    ctrl.setConfig(normalizeConfig(patch, ctrl.getConfig()));
    return ctrl.reloadAndPublish();
  });

  ctx.clients.handle(METHODS.refresh, async () => {
    ctrl.setNotice(null);
    return ctrl.scanDrives();
  });

  ctx.clients.handle(METHODS.selectDrive, async (params?: { id?: string }) => {
    const drive = ctrl.getDrives().find((d) => d.id === params?.id);
    if (!drive) return ctrl.snapshot();
    ctrl.setLocation(drive.id, drive.root);
    ctrl.setNotice(null);
    return ctrl.reloadAndPublish();
  });

  ctx.clients.handle(METHODS.navigate, async (params?: { path?: string }) => {
    const target = typeof params?.path === "string" ? params.path : "";
    const drive = findOwningDrive(target, ctrl.getDrives(), ctrl.platform);
    if (!drive) return ctrl.snapshot();
    ctrl.setLocation(drive.id, target);
    ctrl.setNotice(null);
    return ctrl.reloadAndPublish();
  });

  ctx.clients.handle(METHODS.goUp, async () => {
    const drive = ctrl.getActiveDrive();
    if (!drive || !ctrl.getCanGoUp()) return ctrl.snapshot();
    const parent = dirname(ctrl.getCurrentPath());
    ctrl.setLocation(drive.id, isInsideRoot(parent, drive.root, ctrl.platform) ? parent : drive.root);
    ctrl.setNotice(null);
    return ctrl.reloadAndPublish();
  });

  ctx.clients.handle(METHODS.openEntry, async (params?: { path?: string }) =>
    ctrl.wrapOp(() => {
      const target = typeof params?.path === "string" ? params.path : "";
      if (!findOwningDrive(target, ctrl.getDrives(), ctrl.platform)) throw new Error("outside-drive");
      ctrl.openLocal(target, false);
    }),
  );

  ctx.clients.handle(METHODS.revealEntry, async (params?: { path?: string }) =>
    ctrl.wrapOp(() => {
      const target = typeof params?.path === "string" ? params.path : "";
      if (!findOwningDrive(target, ctrl.getDrives(), ctrl.platform)) throw new Error("outside-drive");
      ctrl.openLocal(target, true);
    }),
  );

  ctx.clients.handle(METHODS.renameEntry, async (params?: EntryParams & { newName?: string }) =>
    ctrl.wrapOp(async () => {
      await ctrl.requireSameDrive(ownDrive(params));
      const next = renameEntryOnDisk(String(params?.path ?? ""), String(params?.newName ?? ""), ctrl.getDrives(), ctrl.platform);
      ctrl.setNotice(textFor(currentLocale()).renamedTip(basename(next)));
    }),
  );

  ctx.clients.handle(METHODS.copyEntry, async (params?: EntryParams) => pick("copy", params));

  ctx.clients.handle(METHODS.cutEntry, async (params?: EntryParams) => pick("cut", params));

  ctx.clients.handle(METHODS.clearClipboard, async () => {
    ctrl.setClipboard(null);
    return ctrl.reloadAndPublish();
  });

  ctx.clients.handle(METHODS.paste, async (params?: { driveId?: string }) =>
    ctrl.wrapOp(async () => {
      const clip = ctrl.getClipboard();
      const dir = ctrl.getCurrentPath();
      if (!clip || !dir) return;
      const from = ownDrive(clip);
      const to = ownDrive({ path: dir, driveId: params?.driveId });
      await ctrl.requireSameDrive(from);
      if (to.id !== from.id) await ctrl.requireSameDrive(to);
      const done = await pasteEntryOnDisk(clip, dir, ctrl.getDrives(), ctrl.platform);
      if (clip.mode === "cut") ctrl.setClipboard(null);
      const copy = textFor(currentLocale());
      const itemName = basename(done.path);
      ctrl.setNotice(done.left > 0 ? copy.pastedPartly(itemName, done.left) : copy.pastedTip(itemName));
    }),
  );

  ctx.clients.handle(METHODS.deleteEntry, async (params?: EntryParams) =>
    ctrl.wrapOp(async () => {
      const target = String(params?.path ?? "");
      const itemName = basename(target);
      await ctrl.requireSameDrive(ownDrive(params));
      await deleteEntryOnDisk(target, ctrl.getDrives(), ctrl.platform);
      if (ctrl.getClipboard()?.path === target) ctrl.setClipboard(null);
      ctrl.setNotice(textFor(currentLocale()).deletedTip(itemName));
    }),
  );

  ctx.clients.handle(METHODS.dragEntry, async (params?: { path?: string }) => {
    const target = typeof params?.path === "string" ? params.path : "";
    if (!findOwningDrive(target, ctrl.getDrives(), ctrl.platform)) return { dropped: false };
    if (!ctrl.hasShelf) {
      ctrl.setNotice(textFor(currentLocale()).dragUnavailable);
      ctrl.reloadAndPublish();
      return { dropped: false };
    }
    try {
      return await ctrl.dragPaths([target]);
    } catch {
      ctrl.setNotice(textFor(currentLocale()).dragUnavailable);
      ctrl.reloadAndPublish();
      return { dropped: false };
    }
  });

  ctx.clients.handle(METHODS.sendToShelf, async (params?: { path?: string }) =>
    ctrl.wrapOp(async () => {
      const target = typeof params?.path === "string" ? params.path : "";
      if (!findOwningDrive(target, ctrl.getDrives(), ctrl.platform)) throw new Error("outside-drive");
      if (!ctrl.hasShelf) {
        ctrl.setNotice(textFor(currentLocale()).dragUnavailable);
        return;
      }
      await ctrl.addShelfPaths([target]);
      ctrl.setNotice(textFor(currentLocale()).sentToShelf(basename(target)));
    }),
  );

  ctx.clients.handle(METHODS.ejectDrive, async (params?: { id?: string }) => ctrl.ejectDrive(params?.id));

  ctx.clients.handle(METHODS.respondPrompt, async (params?: { driveId?: string; answer?: PromptAnswer }) => {
    const answer = params?.answer;
    if (answer !== "yes" && answer !== "no" && answer !== "snooze") return ctrl.snapshot();
    return ctrl.respondPrompt(String(params?.driveId ?? ""), answer);
  });
}
