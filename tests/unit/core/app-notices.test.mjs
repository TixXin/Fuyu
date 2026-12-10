import assert from "node:assert/strict";
import test from "node:test";
import {
  appIdOfAction,
  appRows,
  islandNoticeOf,
  MAX_SELECTED_APPS,
  noticeTitle,
  readSelectedApps,
  toggleApp,
  writeSelectedApps,
} from "../../../src/desktop/ui/features/app-notices/appNotices.ts";

test("the apps config is a JSON string of id and name that reads back the same", () => {
  const apps = [{ id: "com.squirrel.Teams.Teams", name: "Teams" }, { id: "Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows", name: "Outlook" }];
  const saved = writeSelectedApps(apps);
  assert.equal(typeof saved, "string");
  assert.deepEqual(JSON.parse(saved), apps);
  assert.deepEqual(readSelectedApps({ apps: saved }), apps);
});

test("a missing, broken or hand-edited apps config keeps only valid, distinct ids", () => {
  assert.deepEqual(readSelectedApps({}), []);
  assert.deepEqual(readSelectedApps({ apps: "{oops" }), []);
  assert.deepEqual(readSelectedApps({ apps: true }), []);
  const raw = JSON.stringify([{ id: " Teams ", name: " T " }, { id: "teams", name: "dup" }, { id: "" }, { id: "a\"b" }, { name: "no id" }, "x", { id: "Mail" }]);
  assert.deepEqual(readSelectedApps({ apps: raw }), [{ id: "Teams", name: "T" }, { id: "Mail", name: "" }]);
});

test("ticking adds an app once, unticking removes it regardless of case, and the cap holds", () => {
  const one = toggleApp([], { id: "Teams", name: "Teams" }, true);
  assert.deepEqual(toggleApp(one, { id: "TEAMS", name: "Teams" }, true), [{ id: "TEAMS", name: "Teams" }]);
  assert.deepEqual(toggleApp(one, { id: "teams", name: "" }, false), []);
  const full = Array.from({ length: MAX_SELECTED_APPS }, (_, n) => ({ id: `App${n}`, name: "" }));
  assert.equal(toggleApp(full, { id: "Extra", name: "" }, true).length, MAX_SELECTED_APPS);
});

test("rows list recent apps first and keep ticked apps that did not notify since start", () => {
  const rows = appRows(
    [{ id: "Mail", name: "Mail" }, { id: "com.squirrel.Teams.Teams", name: "Teams" }],
    [
      { id: "com.squirrel.teams.teams", name: "", coveredBy: null },
      { id: "com.squirrel.Feishu.Feishu", name: "飞书", coveredBy: "feishu" },
    ],
  );
  assert.deepEqual(rows, [
    { id: "com.squirrel.teams.teams", name: "Teams", checked: true, coveredBy: null },
    { id: "com.squirrel.Feishu.Feishu", name: "飞书", checked: false, coveredBy: "feishu" },
    { id: "Mail", name: "Mail", checked: true, coveredBy: null },
  ]);
});

test("the banner names the app and its open button carries the app id back", () => {
  assert.equal(noticeTitle({ appName: "Teams", title: "Alice" }), "Teams · Alice");
  assert.equal(noticeTitle({ appName: "Teams", title: "Teams" }), "Teams");
  assert.equal(noticeTitle({ appName: "", title: "Alice" }), "Alice");
  const notice = islandNoticeOf(
    { id: "n", appId: "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", appName: "Terminal", title: "Done", body: "Build finished", createdAt: 1, icon: null },
    "app-notices",
    "Open",
  );
  assert.equal(notice.pluginId, "app-notices");
  assert.equal(notice.title, "Terminal · Done");
  assert.equal(notice.body, "Build finished");
  assert.equal(notice.actions.length, 1);
  assert.equal(notice.actions[0].title, "Open");
  assert.equal(appIdOfAction(notice.actions[0].id), "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App");
  assert.equal(appIdOfAction("open:"), null);
  assert.equal(appIdOfAction("dismiss"), null);
});
