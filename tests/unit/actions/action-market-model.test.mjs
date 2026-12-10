import assert from "node:assert/strict";
import test from "node:test";
import { actionStatus, filterActions, localizedText, revocationReason, sortActions } from "../../../src/desktop/ui/features/actions/settings/market/actionMarketModel.ts";

const candidate = (version, more = {}) => ({ version, risk: "low", publishedAt: "2026-11-10T00:00:00Z", fresh: false, warned: false, urgent: false, ...more });
const action = (id, more = {}) => ({
  id, official: id.startsWith("@fuyu/"), publisher: { github: id.split("/")[0].slice(1), official: id.startsWith("@fuyu/") },
  title: { "zh-CN": id, en: id }, description: { "zh-CN": "", en: "" }, icon: null, keywords: [], platforms: null, risk: "low",
  firstPublishedAt: "2026-11-01T00:00:00Z", latestVersion: "1.0.0", installed: null, installedVersion: null, enabled: false,
  candidate: candidate("1.0.0"), blocked: null, revoked: null, ...more,
});

test("the card status follows what is installed and what the market offers", () => {
  assert.equal(actionStatus(action("@a/x")), "install");
  assert.equal(actionStatus(action("@a/x", { installed: "market", installedVersion: "1.0.0", enabled: true, candidate: null })), "installed");
  assert.equal(actionStatus(action("@a/x", { installed: "market", installedVersion: "1.0.0", enabled: false, candidate: null })), "off");
  assert.equal(actionStatus(action("@a/x", { installed: "market", installedVersion: "1.0.0", enabled: true, candidate: candidate("1.1.0") })), "update");
  assert.equal(actionStatus(action("@a/x", { installed: "other", installedVersion: "1.0.0" })), "other");
  assert.equal(actionStatus(action("@a/x", { candidate: null, blocked: { reason: "engines", range: ">=9.0.0" } })), "blocked");
  assert.equal(actionStatus(action("@a/x", { candidate: null })), "none");
});

test("a revoked installed action shows as revoked even when a newer version is on offer", () => {
  const revoked = { level: "disable", reasons: [{ "zh-CN": "钓鱼", en: "Phishing" }, { "zh-CN": "外传", en: "Leaks" }] };
  const item = action("@a/x", { installed: "market", installedVersion: "1.0.0", enabled: false, candidate: candidate("1.1.0"), revoked });
  assert.equal(actionStatus(item), "revoked");
  assert.equal(revocationReason(item, "en"), "Phishing; Leaks");
  assert.equal(actionStatus(action("@a/x", { revoked: { level: "warn", reasons: [] }, installed: "market", installedVersion: "1.0.0", enabled: true, candidate: null })), "installed");
});

test("search matches the id, publisher, keywords and both languages of the title and description", () => {
  const list = [
    action("@someone/gh-search", { title: { "zh-CN": "用 GitHub 搜", en: "Search GitHub" }, keywords: ["code"] }),
    action("@fuyu/todo", { title: { "zh-CN": "存成待办", en: "Save as to-do" } }),
  ];
  assert.deepEqual(filterActions(list, "github").map((item) => item.id), ["@someone/gh-search"]);
  assert.deepEqual(filterActions(list, "待办").map((item) => item.id), ["@fuyu/todo"]);
  assert.deepEqual(filterActions(list, "someone code").map((item) => item.id), ["@someone/gh-search"]);
  assert.deepEqual(filterActions(list, "  ").length, 2);
  assert.deepEqual(filterActions(list, "nothing"), []);
});

test("recommended puts official actions first, newest sorts by first listing, recent by the offered version", () => {
  const list = [
    action("@b/old", { firstPublishedAt: "2026-01-01T00:00:00Z", candidate: candidate("1.0.0", { publishedAt: "2026-11-20T00:00:00Z" }) }),
    action("@fuyu/z", { firstPublishedAt: "2026-06-01T00:00:00Z" }),
    action("@a/new", { firstPublishedAt: "2026-11-01T00:00:00Z", candidate: null }),
  ];
  assert.deepEqual(sortActions(list, "recommended", "en").map((item) => item.id), ["@fuyu/z", "@a/new", "@b/old"]);
  assert.deepEqual(sortActions(list, "newest", "en").map((item) => item.id), ["@a/new", "@fuyu/z", "@b/old"]);
  assert.deepEqual(sortActions(list, "recent", "en").map((item) => item.id), ["@b/old", "@fuyu/z", "@a/new"]);
});

test("localized text falls back from the locale to Chinese, English, then the given fallback", () => {
  assert.equal(localizedText({ "zh-CN": "中", en: "En" }, "en"), "En");
  assert.equal(localizedText({ "zh-CN": "中" }, "en"), "中");
  assert.equal(localizedText(null, "en", "@a/x"), "@a/x");
  assert.equal(localizedText("plain", "zh-CN"), "plain");
});
