import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  applySubmissionPlan,
  buildPrTitleAndBody,
  officialPluginOf,
  parseArgs,
  planOfficialPublish,
  requiredChecksVerdict,
} from "../../../scripts/plugins-v3/publish-official.mjs";

test("parseArgs defaults to dry-run unless --yes is passed", () => {
  assert.equal(parseArgs([]).dryRun, true);
  assert.equal(parseArgs(["--dry-run"]).dryRun, true);
  const yes = parseArgs(["--yes", "--no-auto-merge", "--ref", "HEAD"]);
  assert.equal(yes.dryRun, false);
  assert.equal(yes.yes, true);
  assert.equal(yes.autoMerge, false);
  assert.equal(yes.ref, "HEAD");
  assert.throws(() => parseArgs(["--unknown-flag"]), /Unknown argument/);
});

test("planOfficialPublish separates new plugins, updated plugins, and up-to-date plugins", () => {
  const local = [
    { dir: "weather", name: "@fuyu/weather", version: "1.7.0", commit: "aaa1111111", path: "plugins/v3/official/weather" },
    { dir: "teleprompter", name: "@fuyu/teleprompter", version: "1.0.0", commit: "bbb2222222", path: "plugins/v3/official/teleprompter" },
    { dir: "alarm", name: "@fuyu/alarm", version: "1.2.1", commit: "ccc3333333", path: "plugins/v3/official/alarm" },
  ];
  const market = new Map([
    [
      "weather",
      {
        name: "@fuyu/weather",
        path: "plugins/v3/official/weather",
        versions: [{ version: "1.5.1", repository: "https://github.com/TixXin/fuyu", commit: "old0000000" }],
      },
    ],
    [
      "alarm",
      {
        name: "@fuyu/alarm",
        path: "plugins/v3/official/alarm",
        versions: [{ version: "1.2.1", repository: "https://github.com/TixXin/fuyu", commit: "ccc3333333" }],
      },
    ],
  ]);

  const plan = planOfficialPublish(local, market, {
    mainSha: "ddd4444444",
    currentToolsCommit: "oldtools00",
    toolsChanged: true,
  });

  assert.deepEqual(plan.created.map((item) => item.dir), ["teleprompter"]);
  assert.deepEqual(plan.updated.map((item) => ({ dir: item.dir, previous: item.previous, version: item.version })), [
    { dir: "weather", previous: "1.5.1", version: "1.7.0" },
  ]);
  assert.equal(plan.bumpTools, true);
  assert.equal(plan.nextToolsCommit, "ddd4444444");
});

test("planOfficialPublish does not bump tools when all plugins are already up to date", () => {
  const local = [
    { dir: "alarm", name: "@fuyu/alarm", version: "1.2.1", commit: "ccc3333333", path: "plugins/v3/official/alarm" },
  ];
  const market = new Map([
    [
      "alarm",
      {
        name: "@fuyu/alarm",
        path: "plugins/v3/official/alarm",
        versions: [{ version: "1.2.1", repository: "https://github.com/TixXin/fuyu", commit: "ccc3333333" }],
      },
    ],
  ]);

  const plan = planOfficialPublish(local, market, {
    mainSha: "ddd4444444",
    currentToolsCommit: "oldtools00",
    toolsChanged: true,
  });
  assert.equal(plan.created.length, 0);
  assert.equal(plan.updated.length, 0);
  assert.equal(plan.bumpTools, false);
  assert.equal(plan.nextToolsCommit, null);
});

test("applySubmissionPlan creates new submission and appends without duplicating existing versions", () => {
  const item = {
    dir: "teleprompter",
    name: "@fuyu/teleprompter",
    version: "1.0.0",
    commit: "bbb2222222",
    path: "plugins/v3/official/teleprompter",
  };
  const created = applySubmissionPlan(undefined, item);
  assert.deepEqual(created, {
    name: "@fuyu/teleprompter",
    path: "plugins/v3/official/teleprompter",
    versions: [{ version: "1.0.0", repository: "https://github.com/TixXin/fuyu", commit: "bbb2222222" }],
  });

  const duplicate = applySubmissionPlan(created, item);
  assert.equal(duplicate.versions.length, 1);

  const next = applySubmissionPlan(created, { ...item, version: "1.1.0", commit: "eee5555555" });
  assert.deepEqual(next.versions.map((v) => v.version), ["1.0.0", "1.1.0"]);
});

test("buildPrTitleAndBody summarizes new plugins, updates, and tools bump", () => {
  const { title, body } = buildPrTitleAndBody(
    {
      created: [{ dir: "teleprompter", name: "@fuyu/teleprompter", version: "1.0.0", commit: "bbb2222222" }],
      updated: [{ dir: "weather", name: "@fuyu/weather", previous: "1.5.1", version: "1.7.0", commit: "aaa1111111" }],
      bumpTools: true,
      nextToolsCommit: "ddd4444444abcdef",
    },
    { mainSha: "ddd4444444abcdef" },
  );
  assert.equal(title, "feat(v3): publish 1 new official plugin and 1 official plugin update");
  assert.match(body, /market\/v3\/tools\.json/);
  assert.match(body, /@fuyu\/teleprompter/);
  assert.match(body, /1\.5\.1 -> 1\.7\.0/);
});

test("planOfficialPublish leaves out plugins that declare fuyu.experimental, new or already listed", () => {
  const plugins = [
    { dir: "weather", name: "@fuyu/weather", version: "1.1.0", commit: "a".repeat(40), path: "plugins/v3/official/weather", experimental: [] },
    { dir: "settings-spotlight", name: "@fuyu/settings-spotlight", version: "0.1.0", commit: "b".repeat(40), path: "plugins/v3/official/settings-spotlight", experimental: ["settings.layout/v1"] },
    { dir: "lab", name: "@fuyu/lab", version: "2.0.0", commit: "c".repeat(40), path: "plugins/v3/official/lab", experimental: ["island.x/v1"] },
  ];
  const market = new Map([["lab", { versions: [{ version: "1.0.0" }] }]]);
  const plan = planOfficialPublish(plugins, market);
  assert.deepEqual(plan.created.map((item) => item.dir), ["weather"]);
  assert.deepEqual(plan.updated, []);
  assert.deepEqual(plan.skipped.map((item) => item.dir), ["lab", "settings-spotlight"]);
});

test("requiredChecksVerdict merges only once every required check reported and none failed", () => {
  assert.equal(requiredChecksVerdict([]), "none");
  assert.equal(requiredChecksVerdict(undefined), "none");
  assert.equal(requiredChecksVerdict([{ name: "check", bucket: "pass" }, { name: "v3-report", bucket: "pending" }]), "pending");
  assert.equal(requiredChecksVerdict([{ name: "check", bucket: "pending" }, { name: "v3-report", bucket: "fail" }]), "fail");
  assert.equal(requiredChecksVerdict([{ name: "check", bucket: "pass" }, { name: "v3-report", bucket: "cancel" }]), "fail");
  assert.equal(requiredChecksVerdict([{ name: "check", bucket: "pass" }, { name: "v3-report", bucket: "skipping" }]), "pass");
  assert.equal(requiredChecksVerdict([{ name: "check", bucket: "pass" }, { name: "v3-report", bucket: "pass" }]), "pass");
});

test("planOfficialPublish holds back private official plugins such as the unreleased base-desktop-widgets", () => {
  const pkg = JSON.parse(readFileSync(new URL("../../../plugins/v3/official/base-desktop-widgets/package.json", import.meta.url), "utf8"));
  const unreleased = officialPluginOf(pkg, { dir: "base-desktop-widgets", commit: "eee5555555", path: "plugins/v3/official/base-desktop-widgets" });
  const weather = officialPluginOf({ name: "@fuyu/weather", version: "1.7.0" }, { dir: "weather", commit: "aaa1111111", path: "plugins/v3/official/weather" });
  const plan = planOfficialPublish([unreleased, weather], new Map());
  assert.deepEqual(plan.created.map((item) => item.dir), ["weather"]);
  assert.deepEqual(plan.skipped.map((item) => item.dir), ["base-desktop-widgets"]);
});
