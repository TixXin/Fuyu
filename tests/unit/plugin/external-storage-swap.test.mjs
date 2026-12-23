import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { apply } from "../../../plugins/v3/official/external-storage/src/host.ts";
import { systemDriveCheck } from "../../../plugins/v3/official/external-storage/src/sameDrive.ts";
import { TEXT } from "../../../plugins/v3/official/external-storage/src/text.ts";
import { runOfficialHost, settled } from "./officialHostHarness.mjs";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-ext-swap-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const CHANGED = TEXT.en.opError("drive-changed");
const drive = (id, root) => ({ id, root, name: id, totalBytes: 100, freeBytes: 50, removable: true });

function setup(t, tag) {
  const root = join(scratch, tag, "slot");
  mkdirSync(join(root, "Docs"), { recursive: true });
  writeFileSync(join(root, "report.txt"), "report");
  const state = { drives: [drive("old", root)], same: true, scans: 0 };
  const host = runOfficialHost(
    t,
    (ctx) =>
      apply(ctx, {
        listDrives: async () => {
          state.scans += 1;
          return state.drives;
        },
        checkDrive: async () => state.same,
        watchDrives: () => () => {},
        readVolumeNames: () => [],
      }),
    { services: { "messages/v1": { notify: async () => {} } } },
  );
  return { root, state, host, file: join(root, "report.txt") };
}

test("a delete, rename or paste decided on the old drive does nothing after another one took its place", async (t) => {
  const { root, state, host, file } = setup(t, "rescanned");
  await host.call("getState");
  assert.equal((await host.call("cutEntry", { path: file, driveId: "old" })).clipboard.driveId, "old");
  state.drives = [drive("new", root)];
  const seen = await host.call("refresh");
  assert.equal(seen.clipboard, null);
  assert.equal((await host.call("deleteEntry", { path: file, driveId: "old" })).notice, CHANGED);
  assert.equal((await host.call("renameEntry", { path: file, newName: "x.txt", driveId: "old" })).notice, CHANGED);
  assert.equal((await host.call("cutEntry", { path: file, driveId: "old" })).clipboard, null);
  await host.call("cutEntry", { path: file, driveId: "new" });
  await host.call("navigate", { path: join(root, "Docs") });
  assert.equal((await host.call("paste", { driveId: "old" })).notice, CHANGED);
  assert.deepEqual(readdirSync(root).sort(), ["Docs", "report.txt"]);
  assert.equal(readFileSync(file, "utf8"), "report");
  assert.deepEqual(readdirSync(join(root, "Docs")), []);
});

test("a swap the scan has not seen yet is caught right before the change, and the list is read again", async (t) => {
  const { root, state, host, file } = setup(t, "unseen");
  await host.call("getState");
  await host.call("cutEntry", { path: file, driveId: "old" });
  await host.call("navigate", { path: join(root, "Docs") });
  state.same = false;
  const before = state.scans;
  assert.equal((await host.call("paste", { driveId: "old" })).notice, CHANGED);
  assert.equal((await host.call("deleteEntry", { path: file, driveId: "old" })).notice, CHANGED);
  await settled();
  assert.ok(state.scans > before);
  assert.equal(existsSync(file), true);
  state.same = true;
  await host.call("deleteEntry", { path: file, driveId: "old" });
  assert.equal(existsSync(file), false);
});

test("macOS asks the system which volume is mounted there now", async () => {
  const plist = (uuid) =>
    `<plist><dict><key>VolumeUUID</key><string>${uuid}</string><key>MountPoint</key><string>/Volumes/USB</string><key>Internal</key><false/><key>RemovableMediaOrExternalDevice</key><true/></dict></plist>`;
  const answer = (code, stdout) => systemDriveCheck("darwin", async () => ({ code, stdout, stderr: "" }))(drive("mac:A", "/Volumes/USB"));
  assert.equal(await answer(0, plist("A")), true);
  assert.equal(await answer(0, plist("B")), false);
  assert.equal(await answer(1, ""), false);
  assert.equal(await answer(null, plist("A")), false);
});
