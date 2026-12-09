import assert from "node:assert/strict";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { githubSlug } from "../../../docs/plugins/.vitepress/config.mjs";
import { ISSUE_CODES, check, explainIssue, issueDocsUrl, run } from "../../../packages/plugin-cli/src/index.mjs";

const HELLO = fileURLToPath(new URL("../../../packages/plugin-cli/test/fixtures/hello", import.meta.url));
const ERRORS_PAGE = fileURLToPath(new URL("../../../docs/plugins/errors.md", import.meta.url));

const scratch = mkdtempSync(join(tmpdir(), "plugin-cli-codes-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
let next = 0;

function hello(edit) {
  const dir = join(scratch, `${++next}`, "hello");
  cpSync(HELLO, dir, { recursive: true });
  const file = join(dir, "package.json");
  const pkg = JSON.parse(readFileSync(file, "utf8"));
  edit(pkg);
  writeFileSync(file, `${JSON.stringify(pkg, null, 2)}\n`);
  return dir;
}

function capture(cwd) {
  const stdout = [];
  const stderr = [];
  return {
    io: { cwd, env: {}, stdout: { write: (text) => stdout.push(text) }, stderr: { write: (text) => stderr.push(text) } },
    stdout: () => stdout.join(""),
    stderr: () => stderr.join(""),
  };
}

function troubled() {
  return hello((pkg) => {
    pkg.engines.fuyu = ">=99.0.0 || <0.3.12";
    pkg.description = "Greets you";
    pkg.fuyu.slots.push("island.nope/v1", "island.nada/v1");
    pkg.fuyu.inject.required.push("Timers", "activities");
    pkg.fuyu.experimental = ["ui/v1"];
    pkg.fuyu.colour = "teal";
  });
}

const PLANTED = ["engines", "engines-too-low", "unknown-slot", "service-name", "not-experimental", "unknown", "listing:screenshots", "listing:description-mismatch"];

test("the errors page has one section per documented code, and each code's link lands on it", () => {
  const page = readFileSync(ERRORS_PAGE, "utf8").replaceAll("\r\n", "\n");
  const headings = [...page.matchAll(/^### `([^`]+)`$/gm)].map((match) => match[1]);
  assert.deepEqual([...headings].sort(), Object.keys(ISSUE_CODES).sort());
  const anchors = headings.map((code) => githubSlug(code));
  assert.equal(new Set(anchors).size, anchors.length);
  for (const code of headings) assert.equal(issueDocsUrl(code), `https://tixxin.github.io/Fuyu/errors#${githubSlug(code)}`);
  assert.equal(issueDocsUrl("review:network"), "https://tixxin.github.io/Fuyu/errors#reviewnetwork");
});

test("every error and warning check finds carries its code's fix and link", async () => {
  const result = await check(troubled(), { listing: "warn" });
  const issues = [...result.errors, ...result.warnings];
  for (const code of PLANTED) assert.ok(issues.some((issue) => issue.code === code), code);
  for (const issue of issues) {
    assert.ok(Object.hasOwn(ISSUE_CODES, issue.code), `${issue.code}: ${issue.message}`);
    assert.equal(issue.fix, ISSUE_CODES[issue.code]);
    assert.equal(issue.docs, issueDocsUrl(issue.code));
  }
  assert.deepEqual(explainIssue({ code: "made-up", message: "x" }), { code: "made-up", message: "x" });
});

test("the check command prints the fix and the link under the first issue of each code, and --json carries them", async () => {
  const dir = troubled();
  const text = capture(dir);
  assert.equal(await run(["check"], text.io), 1);
  const stderr = text.stderr().replaceAll("\r\n", "\n");
  assert.match(stderr, /\[unknown-slot\]\n {2}fix: Pick a slot from services-and-slots\.md[^\n]*\n {2}docs: https:\/\/tixxin\.github\.io\/Fuyu\/errors#unknown-slot\n/);
  assert.equal(stderr.split("[unknown-slot]").length - 1, 2);
  assert.equal(stderr.split("errors#unknown-slot").length - 1, 1);
  assert.match(stderr, /\[listing:screenshots\]\n {2}fix: [^\n]+\n {2}docs: https:\/\/tixxin\.github\.io\/Fuyu\/errors#listingscreenshots\n/);
  const json = capture(dir);
  assert.equal(await run(["check", "--json"], json.io), 1);
  const report = JSON.parse(json.stdout());
  for (const issue of [...report.errors, ...report.warnings]) assert.deepEqual([issue.fix, issue.docs], [ISSUE_CODES[issue.code], issueDocsUrl(issue.code)]);
});

test("a package.json that is not JSON stops the build with codes that still explain themselves", async () => {
  const dir = hello(() => {});
  writeFileSync(join(dir, "package.json"), '{ "name": "@someone/fuyu-hello", }');
  const out = capture(dir);
  assert.equal(await run(["check"], out.io), 1);
  assert.match(out.stderr().replaceAll("\r\n", "\n"), /\[json\]\n {2}fix: Fix the JSON syntax of package\.json[^\n]*\n {2}docs: https:\/\/tixxin\.github\.io\/Fuyu\/errors#json\n/);
});
