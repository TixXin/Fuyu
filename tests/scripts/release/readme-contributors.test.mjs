import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";
import {
  CONTRIBUTORS_SVG_PATH,
  mergeContributors,
  renderContributorsSvg,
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
