import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { enterTarget } from "../../../plugins/v3/official/file-search/src/model.ts";
import { scanRecentFiles } from "../../../plugins/v3/official/file-search/src/recent.ts";
import { apply as applyIssues } from "../../../plugins/v3/official/github-issues/src/host.ts";
import { METHODS } from "../../../plugins/v3/official/github-issues/src/model.ts";
import { MAX_SCANNED_APPS, expandHome, scanApplications } from "../../../plugins/v3/official/launcher/src/scanner.ts";
import { runOfficialHost, settled } from "./officialHostHarness.mjs";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-finders-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
const folder = (...parts) => {
  const dir = join(scratch, ...parts);
  mkdirSync(dir, { recursive: true });
  return dir;
};

test("file search: the newest download is listed even in a crowded folder", () => {
  const home = folder("home");
  const downloads = folder("home", "Downloads");
  for (let i = 0; i < 60; i += 1) {
    const file = join(downloads, `a${String(i).padStart(2, "0")}.txt`);
    writeFileSync(file, "");
    utimesSync(file, 1_000_000 + i, 1_000_000 + i);
  }
  writeFileSync(join(downloads, "z-new.pdf"), "");
  assert.equal(scanRecentFiles(process.platform, home, 8)[0].name, "z-new.pdf");
});

test("file search: Enter only opens a result of the text being shown", () => {
  const hits = [{ path: "/a", name: "a", folder: "/", isDir: false }];
  const result = { query: "old", status: "ok", backend: "es", hits, truncated: false, canStart: false, message: "" };
  assert.equal(enterTarget(hits, 0, "new", result), undefined);
  assert.equal(enterTarget(hits, 0, " old ", result), hits[0]);
  assert.equal(enterTarget(hits, 0, "", null), hits[0]);
  assert.equal(enterTarget(hits, -1, "old", result), undefined);
});

const app = (dir, name) => writeFileSync(join(dir, `${name}.lnk`), "");
const names = (apps) => apps.map((item) => item.name);

test("launcher: real apps are not taken for uninstallers or help files", () => {
  const root = folder("noise");
  for (const name of ["Geek Uninstaller", "HelpNDoc", "网站助手", "Uninstall Foo", "卸载微信", "Foo Help", "Read Me", "License", "Foo Website"]) app(root, name);
  assert.deepEqual(names(scanApplications([root], "win32")).sort(), ["Geek Uninstaller", "HelpNDoc", "网站助手"].sort());
});

test("launcher: same-name apps in two extra folders are both listed", () => {
  const [one, two] = [folder("extra-1"), folder("extra-2")];
  app(one, "Tool");
  app(two, "Tool");
  assert.equal(scanApplications([], "win32", [one, two]).length, 2);
});

test("launcher: a pasted folder path works with quotes and forward slashes", () => {
  assert.equal(expandHome('"C:\\My Tools"', "/home/u"), "C:\\My Tools");
  if (process.platform !== "win32") return;
  const root = folder("slashes");
  app(folder("slashes", "Sub"), "Tool");
  assert.equal(scanApplications([], "win32", [expandHome(root.replaceAll("\\", "/"))])[0].folder, "Sub");
});

test("launcher: a crowded extra folder does not push Start menu apps out", () => {
  const [system, extra] = [folder("start"), folder("crowded")];
  app(system, "zz Notes");
  for (let i = 0; i < MAX_SCANNED_APPS + 20; i += 1) app(extra, `aa ${i}`);
  const apps = scanApplications([system], "win32", [extra]);
  assert.equal(apps.length, MAX_SCANNED_APPS);
  assert.ok(names(apps).includes("zz Notes"));
});

const issue = (number, extra = {}) => ({ number, title: `Issue ${number}`, html_url: `https://github.com/a/b/issues/${number}`, updated_at: "2026-11-16T10:00:00Z", comments: 0, user: { login: "x" }, ...extra });
const pulls = (from, count) => Array.from({ length: count }, (_, i) => issue(from - i, { pull_request: {} }));
const reply = (status, body, headers = {}) =>
  new Response(status === 304 ? null : JSON.stringify(body), { status, headers: { "x-ratelimit-remaining": "50", "x-ratelimit-limit": "60", "x-ratelimit-reset": "4000000000", ...headers } });
const numbers = (state, index = 0) => state.groups[index].items.map((item) => item.number);

function startIssues(t, config, answer) {
  const realFetch = globalThis.fetch;
  t.after(() => {
    globalThis.fetch = realFetch;
  });
  globalThis.fetch = async (url, init) => answer(new URL(String(url)), new Headers(init?.headers));
  const dataDir = mkdtempSync(join(scratch, "issues-"));
  writeFileSync(join(dataDir, "config.json"), JSON.stringify(config));
  const notices = [];
  const host = runOfficialHost(t, applyIssues, { dataDir, services: { "messages/v1": { notify: async (notice) => void notices.push(notice) } } });
  return { ...host, notices };
}

test("github issues: a sort change during a refresh is applied", async (t) => {
  const waiting = [];
  const host = startIssues(t, { repos: ["a/b"], sort: "updated" }, async (url) => {
    if (url.searchParams.get("sort") === "updated") await new Promise((resolve) => waiting.push(resolve));
    return reply(200, [issue(url.searchParams.get("sort") === "updated" ? 1 : 2)]);
  });
  await settled();
  const changed = host.call(METHODS.setSettings, { sort: "comments" });
  await settled();
  for (const release of waiting) release();
  assert.deepEqual(numbers(await changed), [2]);
});

test("github issues: alerts are about new issues only, including the first one", async (t) => {
  let all = [];
  const host = startIssues(t, { repos: ["a/b"], notifyNew: true, labels: "" }, (url) => reply(200, url.searchParams.get("labels") ? all.filter((item) => item.number < 5) : all));
  await host.call(METHODS.refresh);
  all = [issue(1)];
  await host.call(METHODS.refresh);
  assert.equal(host.notices.length, 1);
  await host.call(METHODS.setSettings, { labels: "bug" });
  all = [issue(9), issue(1)];
  await host.call(METHODS.setSettings, { labels: "" });
  assert.equal(host.notices.length, 1);
});

test("github issues: a repository that comes back shows its issues again", async (t) => {
  let gone = false;
  const host = startIssues(t, { repos: ["a/b"] }, (_url, headers) => {
    if (gone) return reply(404, { message: "Not Found" });
    return headers.get("if-none-match") === "v1" ? reply(304) : reply(200, [issue(3)], { etag: "v1" });
  });
  await host.call(METHODS.refresh);
  gone = true;
  assert.equal((await host.call(METHODS.refresh)).groups[0].error.kind, "notFound");
  gone = false;
  assert.deepEqual(numbers(await host.call(METHODS.refresh)), [3]);
});

test("github issues: two repositories added at once are both kept", async (t) => {
  const host = startIssues(t, { repos: ["a/b"] }, (url) => (url.pathname.endsWith("/issues") ? reply(200, []) : reply(200, { full_name: url.pathname.slice("/repos/".length) })));
  await host.call(METHODS.refresh);
  await Promise.all([host.call(METHODS.addRepo, { repo: "c/d" }), host.call(METHODS.addRepo, { repo: "e/f" })]);
  assert.deepEqual((await host.call(METHODS.getState)).settings.repos, ["a/b", "c/d", "e/f"]);
});

test("github issues: issues behind a full page of pull requests are found", async (t) => {
  const pages = [pulls(200, 50), pulls(150, 50), [issue(100), issue(99, { pull_request: {} })]];
  const asked = [];
  const host = startIssues(t, { repos: ["a/b"], includePulls: false }, (url) => {
    const page = Number(url.searchParams.get("page") ?? 1);
    asked.push(page);
    return reply(200, pages[page - 1] ?? []);
  });
  assert.deepEqual(numbers(await host.call(METHODS.refresh)), [100]);
  assert.deepEqual(asked, [1, 2, 3]);
  assert.equal((await host.call(METHODS.setSettings, { includePulls: true })).groups[0].items.length, 102);
});
