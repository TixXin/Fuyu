import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { parseVersion } from "@fuyu/plugin-manifest";
import { APP_ENGINE, APP_LATEST_VERSION } from "../src/app/engines.mjs";
import { check, run } from "../src/index.mjs";
import { capture, copyFixture, editJson } from "./helpers.mjs";

const withEngines = (range) => copyFixture("hello", (root) => editJson(join(root, "package.json"), (pkg) => (pkg.engines.fuyu = range)));
const latest = parseVersion(APP_LATEST_VERSION);
const nextMinor = `>=${latest.major}.${latest.minor + 1}.0`;

test("check stops an engines range that leaves out the newest Fuyu, and says what to write", async () => {
  for (const range of [nextMinor, `>${APP_LATEST_VERSION}`, `>=${latest.major + 1}.0.0`, "<0.3.0"]) {
    const result = await check(withEngines(range));
    const errors = result.errors.filter((issue) => issue.code === "engines");
    assert.equal(result.ok, false, range);
    assert.equal(errors.length, 1, range);
    assert.equal(errors[0].path, "engines.fuyu");
    assert.ok(errors[0].message.includes(APP_LATEST_VERSION) && errors[0].message.includes(`"${APP_ENGINE}"`), errors[0].message);
  }
  const out = capture(withEngines(nextMinor));
  assert.equal(await run(["check"], out.io), 1);
  assert.match(out.stderr(), /error: engines\.fuyu: .* \[engines\]/);
});

test("check takes the default range, an older floor and one that starts at the newest Fuyu", async () => {
  for (const range of [APP_ENGINE, ">=0.3.10", `>=${APP_LATEST_VERSION}`, "*"]) {
    const result = await check(withEngines(range));
    assert.deepEqual(result.errors.filter((issue) => issue.code === "engines"), [], range);
  }
});
