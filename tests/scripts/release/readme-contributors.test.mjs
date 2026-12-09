import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";
import {
  CONTRIBUTORS_SVG_PATH,
  PLUGIN_COAUTHORS_PATH,
  buildCommitMessage,
  formatCoAuthorTrailers,
  mergeContributors,
  readPluginCoauthors,
  renderContributorsSvg,
  selectNewPluginCoauthors,
} from "../../../scripts/readme/contributors.mjs";

test("mergeContributors deduplicates across repos, filters bots, and orders by summed contributions", () => {
  const mainRepo = [
    { id: 1, login: "TixXin", type: "User", contributions: 100, avatar_url: "https://avatars.githubusercontent.com/u/1?v=4" },
    { id: 2, login: "ShengLin1001", type: "User", contributions: 20, avatar_url: "https://avatars.githubusercontent.com/u/2?v=4" },
    { id: 99, login: "dependabot[bot]", type: "Bot", contributions: 5, avatar_url: "https://avatars.githubusercontent.com/in/29110?v=4" },
    { id: 3, login: "feiyu-labs", type: "User", contributions: 1, avatar_url: "https://avatars.githubusercontent.com/u/3?v=4" },
  ];
  const pluginRepo = [
    { id: 1, login: "TixXin", type: "User", contributions: 10, avatar_url: "https://avatars.githubusercontent.com/u/1?v=4" },
    { id: 98, login: "github-actions[bot]", type: "Bot", contributions: 50, avatar_url: "https://avatars.githubusercontent.com/in/15368?v=4" },
    { id: 4, login: "pdone", type: "User", contributions: 1, avatar_url: "https://avatars.githubusercontent.com/u/4?v=4" },
    { id: 2, login: "ShengLin1001", type: "User", contributions: 5, avatar_url: "https://avatars.githubusercontent.com/u/2?v=4" },
  ];

  const merged = mergeContributors([mainRepo, pluginRepo]);
  assert.deepEqual(
    merged.map((entry) => [entry.login, entry.contributions]),
    [
      ["TixXin", 110],
      ["ShengLin1001", 25],
      ["feiyu-labs", 1],
      ["pdone", 1],
    ],
  );
});

test("renderContributorsSvg embeds data URIs, escapes XML, and wraps rows past column limit", () => {
  const entries = Array.from({ length: 13 }, (_, index) => ({
    login: index === 0 ? "user&<1>" : `user-${index}`,
    mime: "image/png",
    base64: "iVBORw0KGgo=",
  }));
  const svg = renderContributorsSvg(entries, { columns: 12, cell: 64, gap: 4 });
  assert.match(svg, /width="812" height="132" viewBox="0 0 812 132"/);
  assert.match(svg, /<title>user&amp;&lt;1&gt;<\/title>/);
  assert.match(svg, /<g transform="translate\(0 68\)">/);
  assert.doesNotMatch(svg, /href="https?:/);
});

test("committed contributors.svg is self-contained with inline avatars and no external image URLs", () => {
  assert.equal(existsSync(CONTRIBUTORS_SVG_PATH), true, "docs/assets/readme/contributors.svg is missing");
  const svg = readFileSync(CONTRIBUTORS_SVG_PATH, "utf8").replace(/\r\n/g, "\n");
  assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" width="\d+" height="\d+"/);
  assert.doesNotMatch(svg, /href="https?:/);
  const titles = [...svg.matchAll(/<title>([^<]+)<\/title>/g)].map((match) => match[1]);
  assert.ok(titles.length >= 7, `expected at least 7 contributors, got ${titles.length}`);
  assert.equal(new Set(titles).size, titles.length, "duplicate contributor titles in contributors.svg");
  for (const expected of ["TixXin", "ShengLin1001", "feiyu-labs", "pdone"]) {
    assert.ok(titles.includes(expected), `expected ${expected} in contributors.svg`);
  }
});

test("selectNewPluginCoauthors picks only uncredited human plugin-only contributors", () => {
  const mainRepo = [
    { id: 1, login: "TixXin", type: "User", contributions: 100 },
    { id: 2, login: "ShengLin1001", type: "User", contributions: 20 },
  ];
  const pluginRepo = [
    { id: 1, login: "TixXin", type: "User", contributions: 50 },
    { id: 99, login: "github-actions[bot]", type: "Bot", contributions: 80 },
    { id: 40, login: "pdone-renamed", type: "User", contributions: 1 },
    { id: 30, login: "abramovathekla621", type: "User", contributions: 3 },
    { id: null, login: "anonymous", type: "User", contributions: 1 },
    { id: 20, login: "new-author", type: "User", contributions: 2 },
  ];
  const existing = [{ id: 40, login: "pdone" }];

  const { newlyCredited, nextCoauthors } = selectNewPluginCoauthors(mainRepo, [pluginRepo], existing);
  assert.deepEqual(newlyCredited, [
    { id: 20, login: "new-author" },
    { id: 30, login: "abramovathekla621" },
  ]);
  assert.deepEqual(nextCoauthors, [
    { id: 20, login: "new-author" },
    { id: 30, login: "abramovathekla621" },
    { id: 40, login: "pdone" },
  ]);

  const secondPass = selectNewPluginCoauthors(mainRepo, [pluginRepo], nextCoauthors);
  assert.deepEqual(secondPass.newlyCredited, []);
  assert.deepEqual(secondPass.nextCoauthors, nextCoauthors);
});

test("formatCoAuthorTrailers and buildCommitMessage emit GitHub noreply trailers only when needed", () => {
  assert.equal(buildCommitMessage("docs(readme): refresh contributor avatars", []), "docs(readme): refresh contributor avatars\n");
  assert.deepEqual(
    formatCoAuthorTrailers([
      { id: 123, login: "alice" },
      { id: 0, login: "bad-id" },
      { id: 456, login: "bad\nlogin" },
      { id: 789, login: "bob" },
    ]),
    [
      "Co-authored-by: alice <123+alice@users.noreply.github.com>",
      "Co-authored-by: bob <789+bob@users.noreply.github.com>",
    ],
  );
  assert.equal(
    buildCommitMessage("docs(readme): refresh contributor avatars", [
      { id: 123, login: "alice" },
      { id: 789, login: "bob" },
    ]),
    [
      "docs(readme): refresh contributor avatars",
      "",
      "Co-authored-by: alice <123+alice@users.noreply.github.com>",
      "Co-authored-by: bob <789+bob@users.noreply.github.com>",
      "",
    ].join("\n"),
  );
});

test("committed plugin-coauthors.json is a valid deduplicated array of GitHub user records", () => {
  assert.equal(existsSync(PLUGIN_COAUTHORS_PATH), true, "docs/assets/readme/plugin-coauthors.json is missing");
  const entries = readPluginCoauthors(PLUGIN_COAUTHORS_PATH);
  const seenIds = new Set();
  for (const entry of entries) {
    assert.equal(typeof entry.id, "number");
    assert.ok(Number.isFinite(entry.id) && entry.id > 0);
    assert.equal(typeof entry.login, "string");
    assert.ok(entry.login.trim().length > 0);
    assert.equal(seenIds.has(entry.id), false, `duplicate co-author id ${entry.id}`);
    seenIds.add(entry.id);
  }
});
