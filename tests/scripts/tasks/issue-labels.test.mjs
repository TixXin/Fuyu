import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { childrenIndex, desiredLabels, keepClaim, labelChanges } from "../../../scripts/issues/issueLabels.mjs";
import { LABELS, MODE, PROGRESS, platformOf } from "../../../scripts/issues/labelCatalog.mjs";
import { issueNumbersFor, missingLabels, parseLabelArgs, syncIssueLabels, syncTaskIssues } from "../../../scripts/issues/labelSync.mjs";
import { formatTask } from "../../../scripts/tasks/taskFile.mjs";

const task = (id, fields = {}) => ({ fields: { id, title: `任务 ${id}`, status: "待做", ...fields }, body: "" });
const issue = (number, labels = [], extra = {}) => ({ number, title: `issue ${number}`, state: "OPEN", labels: labels.map((name) => ({ name })), ...extra });

function desired(item, linked, all = linked, landed = () => false) {
  return desiredLabels(item, { tasks: linked, children: childrenIndex(all), landed });
}

test("task status maps to one progress label and claimed tasks get the machine's mode", () => {
  assert.deepEqual(desired(issue(1), [task("F1")]), { progress: PROGRESS.todo, modes: [], warnings: [] });
  assert.equal(desired(issue(1), [task("F1", { needs: "user" })]).progress, PROGRESS.you);
  assert.equal(desired(issue(1), [task("F1", { status: "待用户确认" })]).progress, PROGRESS.you);
  const mac = desired(issue(1), [task("F1", { status: "进行中", host: "tixxindemacbook-air" })]);
  assert.deepEqual([mac.progress, mac.modes], [PROGRESS.doing, [MODE.mac]]);
  const win = desired(issue(1), [task("F1", { status: "进行中", host: "desktop-1td3u0t" })]);
  assert.deepEqual(win.modes, [MODE.windows]);
  const human = desired(issue(1), [task("F1", { status: "进行中", needs: "user", host: "tixxindemacbook-air" })]);
  assert.deepEqual(human.modes, [MODE.human]);
});

test("a finished task is waiting to merge until origin/main has it, then merged", () => {
  const done = [task("F1", { status: "已完成" })];
  assert.equal(desired(issue(1), done).progress, PROGRESS.review);
  assert.equal(desired(issue(1), done, done, (id) => id === "F1").progress, PROGRESS.merged);
});

test("a parent issue follows its subtasks: any one in progress wins, modes are the union", () => {
  const parent = task("C1");
  const all = [
    parent,
    task("C1.1", { parent: "C1", status: "进行中", host: "tixxindeair" }),
    task("C1.2", { parent: "C1", status: "进行中", host: "tixxin-computer" }),
    task("C1.3", { parent: "C1", status: "已完成" }),
  ];
  const result = desired(issue(1), [parent], all);
  assert.equal(result.progress, PROGRESS.doing);
  assert.deepEqual(result.modes.sort(), [MODE.mac, MODE.windows].sort());
  const waiting = [parent, task("C1.1", { parent: "C1", status: "待用户确认" }), task("C1.2", { parent: "C1" })];
  assert.equal(desired(issue(1), [parent], waiting).progress, PROGRESS.you);
});

test("an unknown machine gets no mode and a warning instead of a guess", () => {
  const result = desired(issue(1), [task("F1", { status: "进行中", host: "mystery-box" })]);
  assert.deepEqual(result.modes, []);
  assert.match(result.warnings[0], /mystery-box/);
  assert.equal(platformOf("MacBook-Pro-2"), "mac");
  assert.equal(platformOf("DESKTOP-ABC123"), "windows");
  assert.equal(platformOf(""), null);
});

test("issues without tasks: new ones are triage, trigger labels set progress and mode, Fuxi's labels are kept", () => {
  assert.equal(desired(issue(1, ["bug", "from-wechat"]), []).progress, PROGRESS.triage);
  assert.deepEqual(desired(issue(1, ["claude-fix"]), []), { progress: PROGRESS.doing, modes: [MODE.cloud], warnings: [] });
  assert.deepEqual(desired(issue(1, ["fix-mac", "fix-fg"]), []).modes, [MODE.script]);
  assert.equal(desired(issue(1, ["claude-stuck"]), []).progress, PROGRESS.stuck);
  const fuxi = issue(1, [PROGRESS.doing, MODE.autopilot]);
  assert.deepEqual(labelChanges(fuxi, desired(fuxi, [])), { add: [], remove: [] });
});

test("the pinned contributors showcase issue gets no progress label and loses a stray triage one", () => {
  const showcase = issue(2312, ["contributors-showcase", PROGRESS.triage]);
  assert.deepEqual(desired(showcase, []), { progress: null, modes: [], warnings: [] });
  assert.deepEqual(labelChanges(showcase, desired(showcase, [])), { add: [], remove: [PROGRESS.triage] });
});

test("a claimed task beats an old stuck label, and a linked pull request means waiting to merge", () => {
  const claimed = [task("F1", { status: "进行中", host: "tixxindeair" })];
  assert.equal(desired(issue(1, ["claude-stuck"]), claimed).progress, PROGRESS.doing);
  const withPr = issue(1, ["claude-fix"], { closedByPullRequestsReferences: [{ number: 9 }] });
  assert.equal(desired(withPr, []).progress, PROGRESS.review);
});

test("changes only touch progress and mode labels and drop the stale ones", () => {
  const item = issue(1, ["bug", "from-wechat", PROGRESS.todo, MODE.windows, MODE.autopilot]);
  const want = desired(item, [task("F1", { status: "进行中", host: "tixxindeair" })]);
  assert.deepEqual(labelChanges(item, want), { add: [PROGRESS.doing, MODE.mac], remove: [PROGRESS.todo, MODE.windows] });
  const closed = { ...item, state: "CLOSED" };
  assert.deepEqual(labelChanges(closed, desired(closed, [])), { add: [], remove: [PROGRESS.todo, MODE.windows] });
});

test("label catalog: one progress label each, valid colours, descriptions within GitHub's 100 characters", () => {
  const names = LABELS.map((label) => label.name);
  assert.equal(new Set(names).size, names.length);
  for (const label of LABELS) {
    assert.match(label.color, /^[0-9a-f]{6}$/);
    assert.ok(label.description.length <= 100, label.name);
  }
  assert.deepEqual(missingLabels(LABELS.map((label) => ({ ...label, color: label.color.toUpperCase() }))), []);
  assert.deepEqual(missingLabels([]).length, LABELS.length);
  assert.deepEqual(parseLabelArgs(["--dry-run", "#12"]), { dryRun: true, numbers: [12], quiet: false, keepClaims: false });
  assert.equal(parseLabelArgs(["--keep-claims"]).keepClaims, true);
  assert.throws(() => parseLabelArgs(["--nope"]), /unknown argument/);
});

function repoWith(tasks) {
  const root = mkdtempSync(path.join(tmpdir(), "issue-labels-"));
  mkdirSync(path.join(root, "docs/tasks/F"), { recursive: true });
  for (const item of tasks) writeFileSync(path.join(root, `docs/tasks/F/${item.fields.id}.md`), formatTask(item));
  return root;
}

function fakeGh(issues, labels = LABELS) {
  const calls = [];
  const gh = (args) => {
    calls.push(args);
    if (args[0] === "label" && args[1] === "list") return JSON.stringify(labels);
    if (args[0] === "issue" && args[1] === "list") return JSON.stringify(issues);
    if (args[0] === "issue" && args[1] === "view") return JSON.stringify(issues.find((item) => String(item.number) === args[2]));
    return "";
  };
  return { gh, calls };
}

test("sync edits each issue once with the computed labels, and --dry-run edits nothing", () => {
  const root = repoWith([task("F1", { title: "认领了的", status: "进行中", host: "tixxindeair", issue: "5", owner: "s" })]);
  const issues = [issue(5, [PROGRESS.todo]), issue(6, ["bug"])];
  const dry = fakeGh(issues, []);
  syncIssueLabels(["--dry-run"], { root, gh: dry.gh, log: () => {} });
  assert.deepEqual(dry.calls.filter((args) => args[1] === "edit" || args[1] === "create"), []);
  const real = fakeGh(issues);
  syncIssueLabels([], { root, gh: real.gh, log: () => {} });
  assert.deepEqual(real.calls.filter((args) => args[1] === "edit"), [
    ["issue", "edit", "5", "--add-label", `${PROGRESS.doing},${MODE.mac}`, "--remove-label", PROGRESS.todo],
    ["issue", "edit", "6", "--add-label", PROGRESS.triage],
  ]);
});

test("--keep-claims never moves a claimed or review-ready issue back, but still moves it forward", () => {
  const claimed = issue(1, [PROGRESS.doing, MODE.mac, MODE.autopilot]);
  const stale = desired(claimed, [task("F1")]);
  assert.deepEqual(keepClaim(claimed, stale), { ...stale, progress: PROGRESS.doing, modes: [MODE.mac] });
  assert.deepEqual(labelChanges(claimed, keepClaim(claimed, stale)), { add: [], remove: [] });
  const done = desired(claimed, [task("F1", { status: "已完成" })]);
  assert.equal(keepClaim(claimed, done).progress, PROGRESS.review);
  const review = issue(3, [PROGRESS.review]);
  assert.deepEqual(keepClaim(review, desired(review, [task("F3")])), { progress: PROGRESS.review, modes: [], warnings: [] });
  assert.deepEqual(keepClaim(review, desired(review, [task("F3", { status: "进行中", host: "tixxindeair" })])), { progress: PROGRESS.review, modes: [], warnings: [] });
  const finished = [task("F3", { status: "已完成" })];
  assert.equal(keepClaim(review, desired(review, finished, finished, () => true)).progress, PROGRESS.merged);
  const fresh = issue(2, [PROGRESS.todo]);
  assert.equal(keepClaim(fresh, desired(fresh, [task("F2")])).progress, PROGRESS.todo);
});

test("a task command syncs its own issue and its parents' issues", () => {
  const all = [task("C1", { issue: "10" }), task("C1.1", { parent: "C1", issue: "11" }), task("C1.2", { parent: "C1" }), task("F9")];
  assert.deepEqual(issueNumbersFor(all, ["C1.1"]), [10, 11]);
  assert.deepEqual(issueNumbersFor(all, ["C1.2"]), [10]);
  assert.deepEqual(issueNumbersFor(all, ["F9", "nope"]), []);
});

test("task commands leave GitHub alone outside this repository or when switched off", () => {
  const root = repoWith([task("F1", { title: "t", issue: "5" })]);
  const { gh, calls } = fakeGh([issue(5)]);
  assert.deepEqual(syncTaskIssues(root, ["F1"], { gh, log: () => {} }), []);
  assert.deepEqual(syncTaskIssues(process.cwd(), ["F67"], { gh, log: () => {}, env: { FUYU_ISSUE_LABELS: "0" } }), []);
  assert.deepEqual(calls, []);
});
