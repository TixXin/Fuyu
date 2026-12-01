import assert from "node:assert/strict";
import { test } from "node:test";
import { actionIdOfPath, actionPathOf, actionRevocationOf, canonicalActionText, mergeRevoked, reviewActionText, revocationOf, selectActionVersions, validateIndex, validateRevoked } from "../src/index.mjs";
import { marketAction } from "./actionFixtures.mjs";
import { DAY, NOW, daysAgo, index, iso, makeKey, plugin } from "./fixtures.mjs";

const author = makeKey();

export const actionVersion = (over = {}) => ({
  version: "1.0.0",
  url: "https://raw.githubusercontent.com/TixXin/fuyu-plugins/0123456789abcdef0123456789abcdef01234567/actions/someone/summarize-to-todo.fuyu-action.json",
  sha256: "c".repeat(64),
  size: 900,
  engines: { fuyu: ">=0.8.0" },
  risk: "medium",
  title: { "zh-CN": "总结成待办", en: "Summarize to to-do" },
  description: { "zh-CN": "总结成一句话", en: "One line" },
  icon: "list-plus",
  publishedAt: daysAgo(10),
  reviewedAt: daysAgo(10),
  ...over,
});

const action = (over = {}) => ({ id: "@someone/summarize-to-todo", publisher: { github: "someone", official: false }, versions: [actionVersion()], ...over });
const paths = (actions) => validateIndex({ ...index([plugin({ author })]), actions }).map((problem) => problem.path);

test("an index with well-formed actions has no problems, and one without the field is fine too", () => {
  assert.deepEqual(paths([action(), action({ id: "@someone/other", firstPublishedAt: daysAgo(30), versions: [actionVersion({ platforms: ["windows"], keywords: ["a"], urgent: { reason: { "zh-CN": "修", en: "Fix" } } })] })]), []);
  assert.deepEqual(validateIndex(index([plugin({ author })])), []);
});

test("each action field is checked", () => {
  assert.deepEqual(paths("x"), ["actions"]);
  assert.deepEqual(paths([action({ id: "Someone/x" })]), ["actions[0].id"]);
  assert.deepEqual(paths([action({ publisher: { github: "other", official: false } })]), ["actions[0].publisher.github"]);
  assert.deepEqual(paths([action({ id: "@fuyu/x" })]), ["actions[0].publisher.official", "actions[0].publisher.github"]);
  assert.deepEqual(paths([action({ versions: [] })]), ["actions[0].versions"]);
  assert.deepEqual(
    paths([action({ versions: [actionVersion({ version: "one", url: "http://x.test/a.json", sha256: "C", size: 70000, engines: {}, risk: "huge", title: { en: "x" }, description: "x", icon: "Bad Icon", platforms: ["linux"], publishedAt: "now", reviewedAt: 1 })] })]),
    ["version", "url", "sha256", "size", "engines.fuyu", "risk", "title", "description", "icon", "platforms", "publishedAt", "reviewedAt"].map((field) => `actions[0].versions[0].${field}`),
  );
  assert.deepEqual(paths([action(), action()]), ["actions[1]"]);
  assert.deepEqual(paths([action({ versions: [actionVersion(), actionVersion()] })]), ["actions[0].versions[1]"]);
});

test("the market's official actions are @fuyu/*", () => {
  assert.deepEqual(paths([action({ id: "@fuyu/json-format", publisher: { github: "TixXin", official: true } })]), []);
});

const header = { format: 3, serial: 5, generatedAt: iso(NOW - DAY), expires: iso(NOW + 30 * DAY) };
const reason = { "zh-CN": "钓鱼", en: "Phishing" };
const revokedEntry = (over = {}) => ({ id: "a1", name: "@someone/summarize-to-todo", version: "1.0.0", level: "disable", reason, ...over });

test("the revocation list may name actions, and ids are unique across plugins and actions", () => {
  assert.deepEqual(validateRevoked({ ...header, entries: [], actions: [revokedEntry()], withdrawn: [] }), []);
  assert.deepEqual(validateRevoked({ ...header, entries: [], withdrawn: [] }), []);
  assert.deepEqual(validateRevoked({ ...header, entries: [], actions: [revokedEntry({ level: "off" })], withdrawn: [] }).map((p) => p.path), ["actions[0].level"]);
  assert.deepEqual(validateRevoked({ ...header, entries: [revokedEntry({ name: "@someone/weather" })], actions: [revokedEntry()], withdrawn: [] }).map((p) => p.path), ["actions[0]"]);
  assert.deepEqual(validateRevoked({ ...header, entries: [], actions: [revokedEntry()], withdrawn: [{ id: "a1", reason }] }), []);
});

test("merging keeps action revocations apart from plugin ones and lifts them by id", () => {
  const first = mergeRevoked(null, { ...header, entries: [revokedEntry({ id: "p1", name: "@someone/weather" })], actions: [revokedEntry()], withdrawn: [] });
  assert.deepEqual(first.added, ["p1", "a1"]);
  assert.equal(actionRevocationOf(first.state, "@someone/summarize-to-todo", "1.0.0").level, "disable");
  assert.equal(actionRevocationOf(first.state, "@someone/summarize-to-todo", "1.1.0"), null);
  assert.equal(revocationOf(first.state, "@someone/summarize-to-todo", "1.0.0"), null);
  const lifted = mergeRevoked(first.state, { ...header, serial: 6, entries: [], actions: [], withdrawn: [{ id: "a1", reason }] });
  assert.equal(actionRevocationOf(lifted.state, "@someone/summarize-to-todo", "1.0.0"), null);
  assert.equal(mergeRevoked(null, { ...header, entries: [], withdrawn: [] }).state.actions, undefined);
});

test("versions are chosen like plugin versions: 3-day cooldown, engines, platforms and revocations", () => {
  const listed = action({
    versions: [
      actionVersion({ version: "1.2.0", publishedAt: iso(NOW - DAY) }),
      actionVersion({ version: "1.1.0", publishedAt: daysAgo(5), platforms: ["macos"] }),
      actionVersion({ version: "1.0.0" }),
      actionVersion({ version: "2.0.0", engines: { fuyu: ">=9.0.0" } }),
    ],
  });
  const options = { fuyuVersion: "0.9.0", platform: "windows", now: NOW };
  const fresh = selectActionVersions(listed, options);
  assert.equal(fresh.install.entry.version, "1.0.0");
  assert.equal(fresh.manual.entry.version, "1.2.0");
  assert.deepEqual(fresh.skipped.map((item) => `${item.version}:${item.reason}`), ["1.1.0:platform", "2.0.0:engines"]);
  assert.equal(selectActionVersions(listed, { ...options, installed: "1.0.0" }).autoUpdate, null);
  assert.equal(selectActionVersions(listed, { ...options, installed: "1.0.0", now: NOW + 3 * DAY }).autoUpdate.entry.version, "1.2.0");
  const revocations = mergeRevoked(null, { ...header, entries: [], actions: [revokedEntry({ version: "1.0.0" })], withdrawn: [] }).state;
  const revoked = selectActionVersions(listed, { ...options, revocations });
  assert.equal(revoked.install.entry.version, "1.2.0");
  assert.ok(revoked.skipped.some((item) => item.version === "1.0.0" && item.reason === "revoked"));
});

const text = (doc) => canonicalActionText(doc);
const lowRisk = (over = {}) =>
  marketAction({
    accepts: { input: "text" },
    surfaces: ["selection", "clipboard"],
    steps: [{ type: "openUrl", url: "https://github.com/search?q={{input|url}}" }],
    ...over,
  });

test("review: a valid low-risk update with nothing new is green", () => {
  const review = reviewActionText(text(lowRisk({ version: "1.1.0" })), { previousText: text(lowRisk()), expectedId: "@someone/summarize-to-todo" });
  assert.equal(review.tier, "green");
  assert.deepEqual(review.reasons, []);
  assert.equal(review.summary.risk, "low");
});

test("review: a run step is red even when everything else is fine", () => {
  const review = reviewActionText(text(lowRisk({ steps: [{ type: "run", program: "git", args: ["pull"] }], accepts: { input: "none" }, surfaces: ["island"] })));
  assert.equal(review.tier, "red");
  assert.ok(review.reasons.some((item) => item.code === "run" && item.tier === "red"));
});

test("review: a domain that is not written out is red, since the file does not pass the check", () => {
  const review = reviewActionText(text(lowRisk({ steps: [{ type: "openUrl", url: "https://{{input}}/search" }] })));
  assert.equal(review.tier, "red");
  assert.equal(review.reasons[0].code, "invalid");
  assert.ok(review.check.errors.some((error) => error.path === "steps[0].url"));
});

test("review: first listings, medium steps and new domains, plugins or AI are yellow", () => {
  assert.deepEqual(reviewActionText(text(lowRisk())).reasons.map((item) => item.code), ["first"]);
  assert.deepEqual(reviewActionText(text(marketAction())).reasons.map((item) => item.code), ["medium", "first"]);
  const more = lowRisk({
    version: "1.1.0",
    steps: [
      { id: "sum", type: "ai", task: "summarize", text: "{{input}}" },
      { type: "http", method: "POST", url: "https://api.example.com/x", body: "{{prev}}" },
      { type: "command", plugin: "todos", command: "add" },
    ],
  });
  const review = reviewActionText(text(more), { previousText: text(lowRisk()) });
  assert.equal(review.tier, "yellow");
  assert.deepEqual(review.reasons.map((item) => item.code), ["medium", "new-domains", "new-plugins", "new-ai"]);
  assert.match(review.reasons[1]["zh-CN"], /api\.example\.com/);
});

test("review: a secret the last version did not use is yellow", () => {
  const step = (headers) => ({ type: "http", method: "GET", url: "https://api.github.com/search?q={{input|url}}", headers });
  const before = lowRisk({ steps: [step({ Accept: "application/json" }), { type: "show", text: "{{prev}}" }] });
  const after = lowRisk({ version: "1.1.0", steps: [step({ Authorization: "token {{secret.github}}" }), { type: "show", text: "{{prev}}" }] });
  const review = reviewActionText(text(after), { previousText: text(before) });
  assert.deepEqual(review.reasons.map((item) => item.code), ["medium", "new-secrets"]);
  assert.match(review.reasons[1].en, /github/);
});

test("review: a listed version that cannot be read is red, not a first listing", () => {
  const review = reviewActionText(text(lowRisk({ version: "1.1.0" })), { previousText: "{ not json" });
  assert.equal(review.tier, "red");
  assert.deepEqual(review.reasons.map((item) => item.code), ["previous-unreadable"]);
});

test("review: a run step is named as such, and the reason does not depend on the risk level alone", () => {
  const review = reviewActionText(text(lowRisk({ steps: [{ type: "run", program: "git", args: ["pull"] }], accepts: { input: "none" }, surfaces: ["island"] })));
  assert.deepEqual(review.reasons.filter((item) => item.tier === "red").map((item) => item.code), ["run"]);
});

test("review: not canonical, a wrong id or an old version number is red", () => {
  const doc = lowRisk();
  assert.deepEqual(reviewActionText(JSON.stringify(doc), { previousText: text(doc) }).reasons.map((item) => item.code), ["not-canonical", "not-newer"]);
  assert.equal(reviewActionText(text(doc), { expectedId: "@other/x" }).reasons[0].code, "id-mismatch");
  assert.equal(reviewActionText(text({ ...doc, id: "local/abcd1234" })).tier, "red");
});

test("an action's place in the market repository gives its id", () => {
  assert.equal(actionIdOfPath("actions/SomeOne/summarize-to-todo.fuyu-action.json"), "@someone/summarize-to-todo");
  assert.equal(actionIdOfPath("actions/someone/x/y.fuyu-action.json"), null);
  assert.equal(actionIdOfPath("actions/someone/x.json"), null);
  assert.equal(actionPathOf("SomeOne", "@someone/summarize-to-todo"), "actions/SomeOne/summarize-to-todo.fuyu-action.json");
});
