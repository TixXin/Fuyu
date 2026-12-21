import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fetchGroupMembers } from "../../../scripts/build/contributorsFetch.mjs";

function fuxiSpawn(members) {
  return (cmd, args) => {
    const dir = args[args.indexOf("--avatars-dir") + 1];
    for (const member of members) {
      if (member.avatar) writeFileSync(path.join(dir, member.avatar), Buffer.from(`photo-${member.id}`));
    }
    return { status: 0, stdout: JSON.stringify({ generated_at: "2026-12-21", members }), stderr: "" };
  };
}

test("fetchGroupMembers never writes the photo of an excluded member and drops ids that are not hashed", (t) => {
  const avatarsDir = mkdtempSync(path.join(tmpdir(), "fuyu-group-"));
  t.after(() => rmSync(avatarsDir, { recursive: true, force: true }));
  const warnings = [];
  const spawn = fuxiSpawn([
    { id: "g-0123456789ab", name: "群友甲", feedback: 3, first_seen: "2026-12-01", avatar: "g-0123456789ab.jpg" },
    { id: "g-abcdefabcdef", name: "不想上榜", feedback: 2, first_seen: "2026-12-02", avatar: "g-abcdefabcdef.jpg" },
    { id: "wxid_leaked123", name: "原始微信号", feedback: 1, first_seen: "2026-12-03", avatar: "wxid_leaked123.jpg" },
  ]);
  const excludedNames = new Set(["不想上榜"]);

  const result = fetchGroupMembers([], {
    avatarsDir,
    spawn,
    warn: (line) => warnings.push(line),
    isExcluded: (id, name) => excludedNames.has(name),
  });

  assert.equal(result.refreshed, true);
  assert.deepEqual(result.members.map((member) => member.id), ["g-0123456789ab"]);
  assert.deepEqual(readdirSync(avatarsDir), ["wx-g-0123456789ab.jpg"]);
  assert.equal(existsSync(path.join(avatarsDir, "wx-g-abcdefabcdef.jpg")), false);
  assert.equal(warnings.length, 1);
  assert.doesNotMatch(warnings[0], /wxid_leaked123/);
});
