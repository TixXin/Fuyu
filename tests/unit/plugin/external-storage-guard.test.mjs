import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { listExternalDrives } from "../../../plugins/v3/official/external-storage/src/drives.ts";
import { apply } from "../../../plugins/v3/official/external-storage/src/host.ts";
import { openSpec } from "../../../plugins/v3/official/external-storage/src/ops.ts";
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
