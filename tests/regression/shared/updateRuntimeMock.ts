import { emit } from "@tauri-apps/api/event";
import type { DownloadEvent, UpdateSnapshot } from "../../../src/desktop/ui/features/updater/api";
import { UPDATE_STATE_EVENT } from "../../../src/desktop/ui/features/updater/api";
import { DEMO_UPDATE, playDemoDownload } from "./updateDemo";

let snapshot: UpdateSnapshot = {
  revision: 0, stage: "idle", operation: "upgrade", channel: null, nextVersion: "", notes: "", downloaded: 0, total: 0,
  detail: "", lastCheckedAt: null, lastAttemptAt: null, startedAt: Date.now(), checkFailures: 0, errorKind: null,
};
let failNext: "check" | "install" | "storage" | null = null;
export function failNextUpdaterCall(kind: "check" | "install" | "storage") {
  failNext = kind;
}
async function fail(kind: "check" | "install", detail: string, error: unknown = new Error(detail)) {
  failNext = null;
  await update({ stage: "error", detail, errorKind: kind, checkFailures: snapshot.checkFailures + (kind === "check" ? 1 : 0) });
  throw error;
}
async function update(patch: Partial<UpdateSnapshot>) {
  snapshot = { ...snapshot, ...patch, revision: snapshot.revision + 1 };
  await emit(UPDATE_STATE_EVENT, { ...snapshot });
}

export async function updateRuntimeMock(command: string, args: Record<string, unknown>, demo: boolean) {
  if (command === "updater_state") return { ...snapshot };
  if (command === "updater_notify") return true;
  if (command === "updater_metered") return false;
  if (command === "updater_keep_channel" || command.startsWith("updater_rollback_und") || command === "updater_rollback_switch") return null;
  if (command === "updater_download") {
    await update({ stage: "downloading", downloaded: 0, total: 0 });
    await update({ stage: "ready" });
    return null;
  }
  if (command === "updater_diagnostics") return { osVersion: "Windows build 26100.1", architecture: "x86_64", workbuddyCredits: null };
  if (command === "updater_check") {
    if (["checking", "downloading", "installing"].includes(snapshot.stage)) throw { code: "updater.busy", message: "busy" };
    await update({ stage: "checking", operation: "upgrade", lastAttemptAt: Date.now(), detail: "", errorKind: null });
    if (failNext === "check") return fail("check", "offline");
    await update({ stage: demo ? "available" : "latest", operation: "upgrade", channel: args.channel === "beta" ? "beta" : "stable",
      nextVersion: demo ? DEMO_UPDATE.version : "", notes: demo ? DEMO_UPDATE.body ?? "" : "", lastCheckedAt: Date.now(), checkFailures: 0 });
    return demo ? DEMO_UPDATE : null;
  }
  if (command === "updater_rollback_prepare") {
    if (["checking", "downloading", "installing"].includes(snapshot.stage)) throw { code: "updater.busy", message: "busy" };
    const targetVersion = String(args.targetVersion ?? "");
    await update({ stage: "downloading", operation: "rollback", nextVersion: targetVersion, downloaded: 0, total: 0, detail: "", errorKind: null });
    if (failNext === "install") return fail("install", "failed to download rollback");
    await update({ stage: "ready", operation: "rollback", nextVersion: targetVersion });
    return null;
  }
  if (command === "updater_rollback_install") {
    await update({ stage: "installing", operation: "rollback" });
    await update({ stage: "done", operation: "rollback" });
    return null;
  }
  if (command === "updater_install") {
    if (args.expectedVersion !== snapshot.nextVersion || args.expectedChannel !== snapshot.channel) throw { code: "updater.targetChanged", message: "target changed" };
    await update({ stage: "downloading", downloaded: 0, total: 0, detail: "", errorKind: null });
    if (failNext === "storage") {
      const what = `Fuyu ${snapshot.nextVersion}`;
      const detail = "GitHub: No space left on device";
      return fail("install", `Could not save ${what} to disk: ${detail}`, {
        code: "download.storage",
        args: { what, tried: "GitHub" },
        detail,
        message: `Could not save ${what} to disk.`,
      });
    }
    if (failNext === "install") return fail("install", "failed to unpack");
    await playDemoDownload({ onmessage: (event: DownloadEvent) => {
      if (event.event === "Started") void update({ total: event.data.contentLength ?? 0 });
      if (event.event === "Progress") void update({ downloaded: snapshot.downloaded + event.data.chunkLength });
      if (event.event === "Finished") void update({ stage: "installing" });
    } });
    await update({ stage: "done" });
    return null;
  }
  throw new Error(`Unknown mock updater command ${command}`);
}
