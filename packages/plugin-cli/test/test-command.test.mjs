import assert from "node:assert/strict";
import { existsSync, mkdirSync, realpathSync, symlinkSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { check } from "../src/check.mjs";
import { run } from "../src/cli.mjs";
import { PLUGIN_ENV } from "../src/testing/run.mjs";
import { capture, copyFixture, writeFiles } from "./helpers.mjs";

const BASE = fileURLToPath(new URL("../../plugin-base/", import.meta.url));

const GREETS = `import assert from "node:assert/strict";
import { test } from "node:test";
import { createTestHost } from "@fuyu/plugin-base/testing";
import { greeting } from "../src/greeting.ts";

test("greets on the island", async (t) => {
  const host = await createTestHost();
  t.after(() => host.stop());
  host.expectStatus("running");
  const text: string = await host.call("greet", { who: "Ann" });
  assert.ok(text.startsWith(greeting("Ann", 0).split(" (pid")[0]), text);
  await host.clock.advance(3000);
  assert.deepEqual(host.published.filter((message) => message.topic === "tick").map((message) => message.data), [1, 2, 3]);
  assert.equal(process.env.${PLUGIN_ENV}, host.root);
});

test("a test the name filter leaves out", () => {
  assert.fail("filtered out");
});
`;

const FAILS = `import assert from "node:assert/strict";
import { test } from "node:test";

test("counts wrong", () => {
  const sum: number = 1 + 1;
  assert.equal(sum, 3);
});
`;

function project(files) {
  return copyFixture("hello", (dir) => {
    writeFiles(dir, files);
    const link = join(dir, "node_modules", "@fuyu/plugin-base");
    mkdirSync(dirname(link), { recursive: true });
    symlinkSync(realpathSync(BASE), link, "junction");
  });
}

test("fuyu-plugin test builds the plugin, compiles TypeScript tests and runs them against that build, which check leaves out", async () => {
  const dir = project({ "tests/greet.test.ts": GREETS });
  const out = capture(dir);
  const code = await run(["test", "--name", "greets"], out.io);
  assert.equal(code, 0, out.stdout() + out.stderr());
  assert.match(out.stdout(), /✔ greets on the island/);
  assert.doesNotMatch(out.stdout(), /filter leaves out/);
  assert.ok(existsSync(join(dir, "build", "test", "package", "dist", "host.js")));
  assert.ok(existsSync(join(dir, "build", "test", "tests", "greet.test.mjs")));
  assert.equal(existsSync(join(dir, "build", "package")), false, "a running fuyu-plugin dev keeps its own build");

  const checked = await check(dir);
  const fromBuild = [...checked.errors, ...checked.warnings].filter((issue) => /^build[\\/]/.test(issue.file ?? ""));
  assert.deepEqual(fromBuild, [], "check after npm test does not review the test build as source");
});

test("a failing test fails the command, pointing at the TypeScript line; files given run alone", async () => {
  const dir = project({ "tests/greet.test.ts": GREETS, "tests/math/sum.test.ts": FAILS });
  const out = capture(dir);
  const code = await run(["test", ".", "tests/math/sum.test.ts"], out.io);
  assert.equal(code, 1);
  assert.match(out.stdout(), /✖ counts wrong/);
  assert.match(out.stdout(), /tests[\\/]math[\\/]sum\.test\.ts:6/);
  assert.doesNotMatch(out.stdout(), /greets on the island/);
});

test("without tests, or with a test that does not compile, it says what is wrong", async () => {
  const empty = project({});
  const none = capture(empty);
  assert.equal(await run(["test"], none.io), 1);
  assert.match(none.stderr(), /no tests: put files named \*\.test\.ts/);

  const broken = project({ "tests/broken.test.ts": "const x: number = ;\n" });
  const bad = capture(broken);
  assert.equal(await run(["test"], bad.io), 1);
  assert.match(bad.stderr(), /tests[\\/]broken\.test\.ts:1:\d+/);
});
