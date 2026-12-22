import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { listExternalDrives, parseMacDiskInfo, parseWindowsDrivesJson } from "../../../plugins/v3/official/external-storage/src/drives.ts";
import { apply } from "../../../plugins/v3/official/external-storage/src/host.ts";
import { openSpec, pasteEntryOnDisk, renameEntryOnDisk } from "../../../plugins/v3/official/external-storage/src/ops.ts";
import { runOfficialHost, settled } from "./officialHostHarness.mjs";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-ext-guard-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const PLUGIN = "@fuyu/external-storage";
const makeDrive = (id, name = id) => {
  const root = join(scratch, id);
  mkdirSync(root, { recursive: true });
  return { id, root, name, totalBytes: 100, freeBytes: 50, removable: true };
};
const start = (t, deps, notices = []) => {
  let change = () => {};
  const host = runOfficialHost(
    t,
    (ctx) =>
      apply(ctx, {
        platform: process.platform,
        watchDrives: (onChange) => {
          change = onChange;
          return () => {};
        },
        readVolumeNames: () => [],
        ...deps,
      }),
    { services: { "messages/v1": { notify: async (notice) => void notices.push(notice) } } },
  );
  return { ...host, notices, change: () => change(), press: (action) => host.emit("messages/v1", "action", { source: PLUGIN, pluginId: PLUGIN, action }) };
};

test("the Windows drive list script is valid PowerShell", { skip: process.platform !== "win32" }, async () => {
  let script = "";
  await listExternalDrives("win32", async (_command, args) => {
    script = args.at(-1);
    return { code: 0, stdout: "[]", stderr: "" };
  });
  const probe = "$e=$null;[void][System.Management.Automation.Language.Parser]::ParseInput([Console]::In.ReadToEnd(),[ref]$null,[ref]$e);$e.Count";
  const result = spawnSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", probe], { input: script, encoding: "utf8", windowsHide: true });
  assert.equal(result.stdout.trim(), "0", result.stderr);
});

test("a drive scan that fails is told apart from a scan that found nothing", async () => {
  const answer = (code, stdout) => listExternalDrives("win32", async () => ({ code, stdout, stderr: "" }));
  assert.deepEqual(await answer(0, "[]"), []);
  assert.equal(await answer(1, ""), null);
  assert.equal(await answer(null, ""), null);
  assert.equal(await answer(0, ""), null);
});

test("a failed scan keeps the drives already shown and does not ask about them again", async (t) => {
  const usb = makeDrive("keep");
  let answer = [usb];
  const host = start(t, { listDrives: async () => answer });
  assert.equal((await host.call("getState")).drives.length, 1);
  answer = null;
  assert.equal((await host.call("refresh")).drives.length, 1);
  answer = [usb];
  await host.call("refresh");
  assert.deepEqual(host.notices, []);
});

test("a first scan that fails is tried again on its own", async (t) => {
  let answer = null;
  const host = start(t, { listDrives: async () => answer });
  await settled();
  answer = [makeDrive("later")];
  await host.advance(10_000);
  assert.equal(host.published.at(-1)?.data.drives.length, 1);
  assert.deepEqual(host.notices, []);
});

test("Windows opens a file whose name has shell characters as one path", () => {
  const spec = openSpec("E:\\R&D, 100%\\a & b.txt", "win32", false);
  assert.notEqual(spec.command.toLowerCase(), "cmd.exe");
  assert.deepEqual(spec, { command: "explorer.exe", args: ['"E:\\R&D, 100%\\a & b.txt"'], verbatim: true });
});

test("a slow eject answers the window in time and a second operation does not pile up", async (t) => {
  const usb = makeDrive("slow");
  let done = () => {};
  let ejects = 0;
  const host = start(t, {
    listDrives: async () => [usb],
    ejectDrive: () => {
      ejects += 1;
      return new Promise((resolve) => (done = resolve));
    },
  });
  await host.call("getState");
  let answered = null;
  void host.call("ejectDrive", { id: usb.id }).then((state) => (answered = state));
  await host.advance(5000);
  assert.equal(answered?.ejectingDriveId, usb.id);
  await host.call("ejectDrive", { id: usb.id });
  assert.equal(ejects, 1);
  done({ ok: false, busy: true, reason: "in-use" });
  await settled();
  assert.equal(host.published.at(-1).data.ejectingDriveId, null);
  assert.ok(host.published.at(-1).data.notice);
});

test("a copy that fails halfway leaves nothing behind", { skip: process.platform === "win32" }, async () => {
  const { chmodSync } = await import("node:fs");
  const usb = makeDrive("partial");
  mkdirSync(join(usb.root, "src"));
  mkdirSync(join(usb.root, "out"));
  writeFileSync(join(usb.root, "src", "a.txt"), "a");
  writeFileSync(join(usb.root, "src", "b.txt"), "b");
  chmodSync(join(usb.root, "src", "b.txt"), 0);
  await assert.rejects(pasteEntryOnDisk({ mode: "copy", path: join(usb.root, "src"), name: "src", isDir: true }, join(usb.root, "out"), [usb]));
  assert.deepEqual(readdirSync(join(usb.root, "out")), []);
});

test("two drives inserted together are asked about one after the other", async (t) => {
  const [a, b] = [makeDrive("part-a", "Part A"), makeDrive("part-b", "Part B")];
  let mounted = [];
  const host = start(t, { listDrives: async () => mounted });
  await host.call("getState");
  mounted = [a, b];
  host.change();
  await settled();
  assert.equal(host.notices.length, 1);
  assert.match(host.notices[0].title, /Part A/);
  assert.equal((await host.call("getState")).pendingPrompt.driveId, a.id);
  host.press(host.notices[0].actions[0]);
  await settled();
  assert.equal(host.published.at(-1).data.activeDriveId, a.id);
  assert.match(host.notices[1].title, /Part B/);
  assert.equal((await host.call("getState")).pendingPrompt.driveId, b.id);
});

test("an unanswered question makes room for the next drive once its card is gone", async (t) => {
  const [a, b] = [makeDrive("wait-a", "Wait A"), makeDrive("wait-b", "Wait B")];
  let mounted = [];
  const host = start(t, { listDrives: async () => mounted });
  await host.call("getState");
  mounted = [a, b];
  host.change();
  await settled();
  await host.advance(15_000);
  assert.deepEqual(host.notices.map((notice) => /Wait [AB]/.exec(notice.title)[0]), ["Wait A", "Wait B"]);
});

test("a drive plugged in during a scan is picked up by one more scan", async (t) => {
  const usb = makeDrive("during");
  let mounted = [];
  let release = null;
  let hold = false;
  const host = start(t, {
    listDrives: async () => {
      const seen = mounted;
      if (hold) await new Promise((resolve) => (release = resolve));
      return seen;
    },
  });
  await host.call("getState");
  hold = true;
  host.change();
  await settled();
  mounted = [usb];
  host.change();
  hold = false;
  release();
  await settled(60);
  assert.equal(host.published.at(-1).data.drives.length, 1);
});

test("a folder that cannot be read says so and falls back to the drive", async (t) => {
  const usb = makeDrive("gone");
  mkdirSync(join(usb.root, "Docs"));
  writeFileSync(join(usb.root, "top.txt"), "x");
  const host = start(t, { listDrives: async () => [usb] });
  await host.call("getState");
  await host.call("navigate", { path: join(usb.root, "Docs") });
  rmSync(join(usb.root, "Docs"), { recursive: true });
  const state = await host.call("refresh");
  assert.match(state.notice, /Docs/);
  assert.equal(state.currentPath, usb.root);
  assert.deepEqual(state.entries.map((entry) => entry.name), ["top.txt"]);
});

test("renaming can change only the letter case, and never replaces another file", () => {
  const usb = makeDrive("case");
  writeFileSync(join(usb.root, "readme.txt"), "one");
  writeFileSync(join(usb.root, "other.txt"), "two");
  renameEntryOnDisk(join(usb.root, "readme.txt"), "README.txt", [usb]);
  assert.deepEqual(readdirSync(usb.root).sort(), ["README.txt", "other.txt"]);
  assert.throws(() => renameEntryOnDisk(join(usb.root, "README.txt"), "other.txt", [usb]), /already-exists/);
  assert.equal(existsSync(join(usb.root, "README.txt")), true);
});

test("drive names are readable and empty card readers stay out", () => {
  const plist = "<plist><dict><key>VolumeName</key><string>R&amp;D &#38; &lt;Lab&gt;</string><key>MountPoint</key><string>/Volumes/x</string><key>Internal</key><false/><key>RemovableMediaOrExternalDevice</key><true/></dict></plist>";
  assert.equal(parseMacDiskInfo("/Volumes/x", plist)?.name, "R&D & <Lab>");
  const rows = [
    { letter: "H", label: "", driveType: 2, busType: "Removable", totalBytes: null, freeBytes: null },
    { letter: "I", label: "Card", driveType: 2, busType: "Removable", totalBytes: 100, freeBytes: 50 },
  ];
  assert.deepEqual(parseWindowsDrivesJson(JSON.stringify(rows)).map((item) => item.letter), ["I"]);
});
