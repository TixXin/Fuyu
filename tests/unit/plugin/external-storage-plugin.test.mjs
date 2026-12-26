import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { build, check } from "../../../packages/plugin-cli/src/index.mjs";
import { fileShelfV1, messagesV1 } from "../../../packages/plugin-services/src/index.mjs";
import { DEFAULT_CONFIG, normalizeConfig } from "../../../plugins/v3/official/external-storage/src/config.ts";
import { parseMacDiskInfo, parseWindowsDrivesJson } from "../../../plugins/v3/official/external-storage/src/drives.ts";
import { formatBytes } from "../../../plugins/v3/official/external-storage/src/types.ts";
import { apply } from "../../../plugins/v3/official/external-storage/src/host.ts";
import {
  deleteEntryOnDisk,
  listDirectory,
  openSpec,
  pasteEntryOnDisk,
  renameEntryOnDisk,
} from "../../../plugins/v3/official/external-storage/src/ops.ts";
import { DrivePromptTracker } from "../../../plugins/v3/official/external-storage/src/prompts.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/external-storage", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-ext-storage-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

test("parseWindowsDrivesJson filters removable and USB external disks and ignores fixed internal drives", () => {
  const sample = JSON.stringify([
    { letter: "C", label: "Windows", driveType: 3, busType: "NVMe", totalBytes: 500_000, freeBytes: 100_000, serial: "1111" },
    { letter: "E", label: "BackupUSB", driveType: 2, busType: "Removable", fileSystem: "exFAT", totalBytes: 64_000, freeBytes: 32_000, serial: "A1B2" },
    { letter: "F", label: "", driveType: 3, busType: "USB", fileSystem: "NTFS", totalBytes: 1_000_000, freeBytes: 400_000, serial: "C3D4" },
  ]);
  const drives = parseWindowsDrivesJson(sample);
  assert.equal(drives.length, 2);
  assert.deepEqual(
    drives.map((d) => [d.id, d.root, d.name, d.fileSystem]),
    [
      ["win:E:A1B2", "E:\\", "BackupUSB", "exFAT"],
      ["win:F:C3D4", "F:\\", "F:", "NTFS"],
    ],
  );
  assert.equal(parseWindowsDrivesJson("not json").length, 0);
  assert.equal(formatBytes(1536), "1.5 KB");
  assert.equal(formatBytes(null), "—");
});

test("parseMacDiskInfo accepts external volumes and excludes internal Macintosh HD", () => {
  const externalPlist = `
    <plist version="1.0"><dict>
      <key>VolumeName</key><string>TravelSSD</string>
      <key>MountPoint</key><string>/Volumes/TravelSSD</string>
      <key>VolumeUUID</key><string>UUID-123</string>
      <key>FilesystemName</key><string>APFS</string>
      <key>Internal</key><false/>
      <key>RemovableMediaOrExternalDevice</key><true/>
      <key>TotalSize</key><integer>500000000000</integer>
      <key>APFSContainerFree</key><integer>200000000000</integer>
    </dict></plist>
  `;
  const drive = parseMacDiskInfo("/Volumes/TravelSSD", externalPlist);
  assert.ok(drive);
  assert.equal(drive.id, "mac:UUID-123");
  assert.equal(drive.name, "TravelSSD");
  assert.equal(drive.totalBytes, 500_000_000_000);
  assert.equal(drive.freeBytes, 200_000_000_000);

  const internalPlist = `
    <plist version="1.0"><dict>
      <key>VolumeName</key><string>Macintosh HD</string>
      <key>MountPoint</key><string>/</string>
      <key>Internal</key><true/>
      <key>RemovableMediaOrExternalDevice</key><false/>
    </dict></plist>
  `;
  assert.equal(parseMacDiskInfo("/", internalPlist), null);
});

test("DrivePromptTracker stays quiet on startup, respects No until unplugged, and re-prompts on snooze", () => {
  const tracker = new DrivePromptTracker();
  const usbA = { id: "win:E:1", root: "E:\\", name: "USB A", totalBytes: 100, freeBytes: 50, removable: true };
  const usbB = { id: "win:F:2", root: "F:\\", name: "USB B", totalBytes: 100, freeBytes: 50, removable: true };

  const init = tracker.sync([usbA], { initial: true, promptOnInsert: true, now: 1000 });
  assert.equal(init.toPrompt.length, 0);
  assert.equal(tracker.pending(), null);

  const ins = tracker.sync([usbA, usbB], { initial: false, promptOnInsert: true, now: 2000 });
  assert.deepEqual(ins.toPrompt.map((d) => d.id), [usbB.id]);
  assert.equal(tracker.pending()?.driveId, usbB.id);

  tracker.respond(usbB.id, "no", { snoozeMs: 300_000, now: 2500 });
  assert.equal(tracker.pending(), null);
  assert.equal(tracker.isDismissed(usbB.id), true);
  assert.equal(tracker.sync([usbA, usbB], { initial: false, promptOnInsert: true, now: 3000 }).toPrompt.length, 0);

  const removed = tracker.sync([usbA], { initial: false, promptOnInsert: true, now: 4000 });
  assert.deepEqual(removed.removedIds, [usbB.id]);
  assert.equal(tracker.isDismissed(usbB.id), false);

  const reinserted = tracker.sync([usbA, usbB], { initial: false, promptOnInsert: true, now: 5000 });
  assert.deepEqual(reinserted.toPrompt.map((d) => d.id), [usbB.id]);

  tracker.respond(usbB.id, "snooze", { snoozeMs: 60_000, now: 5500 });
  assert.equal(tracker.pending(), null);
  assert.equal(tracker.dueSnooze(usbB.id, [usbA, usbB], { promptOnInsert: true, now: 30_000 }), null);
  const due = tracker.dueSnooze(usbB.id, [usbA, usbB], { promptOnInsert: true, now: 70_000 });
  assert.equal(due?.id, usbB.id);
  assert.equal(tracker.pending()?.driveId, usbB.id);
});

test("disk operations browse, sort, hide system files, rename, copy, cut, delete and enforce drive root confinement", async () => {
  const driveRoot = join(scratch, "usb-root");
  const outsideFile = join(scratch, "outside.txt");
  mkdirSync(join(driveRoot, "Photos"), { recursive: true });
  mkdirSync(join(driveRoot, "System Volume Information"), { recursive: true });
  writeFileSync(join(driveRoot, ".hidden"), "secret");
  writeFileSync(join(driveRoot, "note.txt"), "hello");
  writeFileSync(outsideFile, "untouched");

  const drive = { id: "mock:1", root: driveRoot, name: "MockUSB", totalBytes: 1000, freeBytes: 500, removable: true };
  const drives = [drive];

  const hiddenOff = listDirectory(drive, driveRoot, { showHidden: false, sortBy: "name" });
  assert.deepEqual(hiddenOff.entries.map((e) => e.name), ["Photos", "note.txt"]);
  assert.equal(hiddenOff.canGoUp, false);

  const hiddenOn = listDirectory(drive, driveRoot, { showHidden: true, sortBy: "name" });
  assert.ok(hiddenOn.entries.some((e) => e.name === ".hidden"));

  const renamed = renameEntryOnDisk(join(driveRoot, "note.txt"), "readme.txt", drives);
  assert.equal(existsSync(renamed), true);
  assert.throws(() => renameEntryOnDisk(renamed, "../escape.txt", drives), /invalid-name/);
  assert.throws(() => renameEntryOnDisk(outsideFile, "hacked.txt", drives), /outside-drive/);

  const { path: copied } = await pasteEntryOnDisk({ mode: "copy", path: renamed, name: "readme.txt", isDir: false }, driveRoot, drives);
  assert.equal(copied.endsWith("readme (1).txt"), true);
  assert.equal(readFileSync(copied, "utf8"), "hello");

  const { path: moved, left } = await pasteEntryOnDisk({ mode: "cut", path: copied, name: "readme (1).txt", isDir: false }, join(driveRoot, "Photos"), drives);
  assert.equal(existsSync(copied), false);
  assert.equal(existsSync(moved), true);
  assert.equal(left, 0);
  await assert.rejects(
    () => pasteEntryOnDisk({ mode: "copy", path: join(driveRoot, "Photos"), name: "Photos", isDir: true }, join(driveRoot, "Photos"), drives),
    /into-self/,
  );

  await deleteEntryOnDisk(moved, drives);
  assert.equal(existsSync(moved), false);
  await assert.rejects(() => deleteEntryOnDisk(driveRoot, drives), /cannot-modify-root/);
  await assert.rejects(() => deleteEntryOnDisk(outsideFile, drives), /outside-drive/);
  assert.deepEqual(openSpec("E:\\a.txt", "win32", true), { command: "explorer.exe", args: ["/select,E:\\a.txt"] });
  assert.deepEqual(openSpec("/Volumes/USB/a.txt", "darwin", true), { command: "open", args: ["-R", "/Volumes/USB/a.txt"] });
});

test("external-storage host handles insert prompts, actions, dragOut, shelf add, eject and strict market check", async () => {
  const checkRes = await check(PLUGIN_DIR, { official: true, allowExperimental: false });
  assert.equal(checkRes.ok, true, JSON.stringify(checkRes.errors));
  assert.deepEqual(checkRes.errors, []);
  const built = await build(PLUGIN_DIR, { official: true, outDir: join(scratch, "built") });
  assert.equal(built.manifest.name, "@fuyu/external-storage");
  assert.deepEqual(built.manifest.fuyu.network, []);

  const driveDir = join(scratch, "host-usb");
  mkdirSync(join(driveDir, "Docs"), { recursive: true });
  writeFileSync(join(driveDir, "Docs", "plan.md"), "# C222");
  const mockDrive = { id: "win:E:HOST", root: driveDir, name: "WorkUSB (E:)", letter: "E", totalBytes: 64_000, freeBytes: 32_000, removable: true };

  let mounted = [];
  let triggerWatch = () => {};
  const notices = [];
  const actionListeners = [];
  const dragged = [];
  const addedShelf = [];
  const openedPages = [];
  const openedLocal = [];
  const timers = [];

  const dataDir = join(scratch, "host-data");
  mkdirSync(dataDir, { recursive: true });
  const handlers = new Map();
  const ctx = {
    dataDir,
    clients: { handle: (m, fn) => handlers.set(m, fn), publish: () => {} },
    commands: { register: () => {} },
    island: { open: (page) => void openedPages.push(page) },
    services: {
      get: (def) => {
        if (def === messagesV1) {
          return {
            notify: async (n) => {
              notices.push(n);
              return { shown: true, receivedAt: Date.now() };
            },
            on: (event, fn) => {
              if (event === "action") actionListeners.push(fn);
              return () => {};
            },
          };
        }
        if (def === fileShelfV1) {
          return {
            drag: async ({ paths }) => {
              dragged.push(...paths);
              return { dropped: true };
            },
            add: async ({ paths }) => {
              addedShelf.push(...paths);
              return { items: [] };
            },
          };
        }
        return {};
      },
    },
    setTimeout: (fn, ms) => {
      const entry = { fn, ms, cancelled: false };
      timers.push(entry);
      return () => {
        entry.cancelled = true;
      };
    },
    setInterval: () => async () => {},
  };

  let clock = 10_000;
  let ejectBusy = true;
  apply(ctx, {
    platform: "win32",
    listDrives: async () => [...mounted],
    ejectDrive: async (d) => {
      if (ejectBusy) return { ok: false, busy: true, reason: "in-use" };
      mounted = mounted.filter((item) => item.id !== d.id);
      return { ok: true };
    },
    watchDrives: (cb) => {
      triggerWatch = cb;
      return () => {};
    },
    openPath: (p, reveal) => openedLocal.push([p, reveal]),
    now: () => clock,
  });

  const call = (method, params) => handlers.get(method)(params);
  const initial = await call("getState");
  assert.equal(initial.drives.length, 0);
  assert.deepEqual(normalizeConfig({ snoozeMinutes: 99 }), DEFAULT_CONFIG);

  mounted = [mockDrive];
  triggerWatch();
  await new Promise((r) => setTimeout(r, 20));
  assert.equal(notices.length, 1);
  assert.deepEqual(notices[0].actions.length, 3);

  actionListeners[0]({ pluginId: "@fuyu/external-storage", source: "@fuyu/external-storage", action: notices[0].actions[0] });
  await new Promise((r) => setTimeout(r, 20));
  assert.deepEqual(openedPages, ["@fuyu/external-storage"]);

  const nav = await call("navigate", { path: join(driveDir, "Docs") });
  assert.equal(nav.canGoUp, true);
  assert.deepEqual(nav.entries.map((e) => e.name), ["plan.md"]);

  const filePath = join(driveDir, "Docs", "plan.md");
  const dragRes = await call("dragEntry", { path: filePath });
  assert.deepEqual(dragRes, { dropped: true });
  assert.deepEqual(dragged, [filePath]);

  await call("sendToShelf", { path: filePath });
  assert.deepEqual(addedShelf, [filePath]);

  await call("openEntry", { path: filePath });
  await call("revealEntry", { path: filePath });
  assert.deepEqual(openedLocal, [
    [filePath, false],
    [filePath, true],
  ]);

  const up = await call("goUp");
  assert.equal(up.canGoUp, false);

  const busyRes = await call("ejectDrive", { id: mockDrive.id });
  assert.equal(busyRes.drives.length, 1);
  assert.ok(busyRes.notice);

  ejectBusy = false;
  const ejected = await call("ejectDrive", { id: mockDrive.id });
  assert.equal(ejected.drives.length, 0);
});
