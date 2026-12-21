import assert from "node:assert/strict";
import test from "node:test";
import { runContributorsIssue } from "../../../scripts/build/contributorsIssue.mjs";
import { renderShowcaseBodyWithinLimit, SHOWCASE_TITLE } from "../../../scripts/build/contributorsIssueRender.mjs";

function fakeGitHub() {
  const state = { issue: null, comments: [], patches: 0, failPatchesAfter: Infinity, failComments: false };
  const ok = (stdout = "{}") => ({ status: 0, stdout, stderr: "" });
  const fail = () => ({ status: 1, stdout: "", stderr: "HTTP 502" });
  const spawn = (cmd, args, opts = {}) => {
    const method = args.includes("-X") ? args[args.indexOf("-X") + 1] : "GET";
    const endpoint = args.find((arg) => arg.startsWith("repos/")) || "";
    const payload = opts.input ? JSON.parse(opts.input) : null;
    if (args[1] === "graphql") return ok();
    if (method === "GET" && endpoint.includes("/issues?labels")) return ok(JSON.stringify(state.issue ? [state.issue] : []));
    if (method === "GET") return ok();
    if (method === "PUT") return ok();
    if (method === "POST" && endpoint.endsWith("/issues")) {
      state.issue = { number: 7, node_id: "I_7", title: payload.title, body: payload.body, html_url: "https://example.test/7" };
      return ok(JSON.stringify(state.issue));
    }
    if (method === "PATCH") {
      state.patches += 1;
      if (state.patches > state.failPatchesAfter) return fail();
      state.issue.body = payload.body;
      return ok();
    }
    if (method === "POST" && endpoint.endsWith("/comments")) {
      if (state.failComments) return fail();
      state.comments.push(payload.body);
      return ok();
    }
    return fail();
  };
  return { state, spawn };
}

const quiet = { fetchPlugins: async () => [], log: () => {}, warn: () => {} };
const mentionsIn = (comments) => comments.flatMap((body) => body.match(/@[A-Za-z0-9-]+/g) || []);

for (const okWrites of [0, 1]) test(`a failed body write after ${okWrites} recorded batch(es) never mentions the same people again`, async () => {
  const gh = fakeGitHub();
  gh.state.failPatchesAfter = okWrites;
  await assert.rejects(
    runContributorsIssue({ apply: true, create: true }, { ...quiet, spawn: gh.spawn }),
    new RegExp(`Could not record welcome batch ${okWrites + 1}/`),
  );
  assert.equal(gh.state.comments.length, okWrites);

  gh.state.failPatchesAfter = Infinity;
  const second = await runContributorsIssue({ apply: true }, { ...quiet, spawn: gh.spawn });
  const third = await runContributorsIssue({ apply: true }, { ...quiet, spawn: gh.spawn });

  const all = mentionsIn(gh.state.comments);
  assert.ok(all.length > 10);
  assert.equal(new Set(all).size, all.length);
  assert.ok(second.newcomers.length > 0);
  assert.equal(third.newcomers.length, 0);
});

test("a failed welcome comment rolls its batch back so it is retried once, not lost or repeated", async () => {
  const gh = fakeGitHub();
  await runContributorsIssue({ apply: true, create: true }, { ...quiet, spawn: gh.spawn });
  const posted = gh.state.comments.length;
  gh.state.issue.body = gh.state.issue.body.replace(/"mentioned":\[[^\]]*\]/, "\"mentioned\":[]");
  gh.state.comments = [];
  gh.state.failComments = true;
  await assert.rejects(runContributorsIssue({ apply: true }, { ...quiet, spawn: gh.spawn }), /rolled back/);
  gh.state.failComments = false;
  await runContributorsIssue({ apply: true }, { ...quiet, spawn: gh.spawn });
  assert.equal(gh.state.comments.length, posted);
});

test("an issue that only carries the label, without the showcase title and marker, is left alone", async () => {
  const gh = fakeGitHub();
  gh.state.issue = { number: 3, node_id: "I_3", title: "Some bug", body: "steps to reproduce", html_url: "u" };
  const result = await runContributorsIssue({ apply: true }, { ...quiet, spawn: gh.spawn });
  assert.equal(result.created, false);
  assert.equal(gh.state.patches, 0);
  assert.deepEqual(gh.state.comments, []);
  assert.equal(gh.state.issue.body, "steps to reproduce");
  assert.notEqual(gh.state.issue.title, SHOWCASE_TITLE);
});

test("renderShowcaseBodyWithinLimit folds the avatar grids when the body is too long and refuses past the limit", () => {
  const groupMembers = Array.from({ length: 200 }, (_, i) => ({ id: `g-${String(i).padStart(12, "0")}`, name: `群友${i}`, feedback: 1, avatar: `wx-g-${i}.jpg` }));
  const options = { dataset: { codeContributors: [], reporters: [], groupMembers, generatedAt: "2026-12-21" }, bannerHash: "x" };
  const full = renderShowcaseBodyWithinLimit(options, 1_000_000);
  const folded = renderShowcaseBodyWithinLimit(options, full.length - 1);
  assert.match(full, /wx-g-0\.jpg/);
  assert.doesNotMatch(folded, /wx-g-0\.jpg/);
  assert.match(folded, /<details>\n<summary>展开名单 \/ Show all 200<\/summary>/);
  assert.throws(() => renderShowcaseBodyWithinLimit(options, 500), /even in compact form/);
});
