import assert from "node:assert/strict";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { build, check } from "@fuyu/plugin-cli";
import { validateManifest } from "@fuyu/plugin-manifest";
import { TEMPLATES, TEMPLATE_SPECS, main, normalizeOptions, projectFiles } from "@fuyu/create-plugin";
import { ESLINT, TSC, generate, run, tempDir } from "./helpers.mjs";
import { templateChoice } from "../src/main.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

for (const template of TEMPLATES) {
  test(`the ${template} template type-checks, lints, passes fuyu-plugin check and its own npm test`, async () => {
    const { options } = generate({ name: `t-${template}`, template });
    const dir = options.dir;
    for (const [tool, args] of [[TSC, ["-p", "."]], [ESLINT, ["."]]]) {
      const result = run(dir, tool, args);
      assert.equal(result.status, 0, `${tool}: ${result.output}`);
    }
    const result = await check(dir, { allowExperimental: false });
    assert.deepEqual(result.errors, [], JSON.stringify(result.errors, null, 2));
    const warnings = result.warnings.filter((issue) => issue.code !== "review:dependencies");
    assert.deepEqual(warnings, [], JSON.stringify(warnings, null, 2));
    const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    assert.equal(pkg.scripts.test, TEMPLATE_SPECS[template].testScript);
    if (pkg.scripts.test === "fuyu-plugin test") {
      const tests = run(dir, "@fuyu/plugin-cli/bin/fuyu-plugin.mjs", ["test"]);
      assert.equal(tests.status, 0, tests.output);
      const passed = tests.stdout.match(/^✔ .+$/gm) ?? [];
      assert.ok(passed.length >= 2, `the template's own tests ran: ${tests.output}`);
      assert.doesNotMatch(tests.stdout, /^✖/m);
    }
  });
}

test("the templates without an island page leave out the island example's files and point README at their own", () => {
  for (const template of ["command", "search-source", "clipboard-action"]) {
    const files = projectFiles(normalizeOptions({ owner: "ann", name: "x", template, dir: "x" }));
    for (const gone of ["src/island.tsx", "src/settings.tsx", "src/timers.ts", "shots/sample.ts"]) assert.equal(files.has(gone), false, `${template}: ${gone}`);
    assert.ok(files.has("tests/host.test.ts"), template);
    assert.doesNotMatch(files.get("README.md"), /timers\/v1/, template);
    const pkg = JSON.parse(files.get("package.json"));
    assert.equal(validateManifest(pkg, { stage: "source", allowExperimental: false }).ok, true, template);
    assert.equal(pkg.fuyu.client, undefined, template);
  }
});

test("the command template declares a view command that the host gives a view", () => {
  const files = projectFiles(normalizeOptions({ owner: "ann", name: "snips", template: "command", dir: "x" }));
  const pkg = JSON.parse(files.get("package.json"));
  assert.deepEqual(pkg.fuyu.commands.map((command) => [command.id, command.mode]), [["snippets", "view"]]);
  assert.deepEqual(pkg.fuyu.inject.required, ["commands"]);
});

const SEAMS_STUB = `export const name = "seams-stub";
export function apply(ctx) {
  const seen = (globalThis.seamsStub = { sources: [], actions: [] });
  const add = (list) => (spec) => (list.push(spec), () => list.splice(list.indexOf(spec), 1));
  ctx.reflect.accessor("searchSources", { get: () => ({ register: add(seen.sources), changed: () => true }) });
  ctx.reflect.accessor("clipboardActions", { get: () => ({ register: add(seen.actions) }) });
  ctx.provide("search.sources", {});
  ctx.provide("clipboard.actions", {});
}
`;

test("built search-source and clipboard-action plugins register into the seams once those are there", async () => {
  const data = tempDir("seams");
  const app = join(data, "app");
  mkdirSync(join(app, "seams-stub"), { recursive: true });
  writeFileSync(
    join(app, "builtins.json"),
    JSON.stringify({ format: 1, plugins: [{ id: "seams-stub", kind: "builtin", root: "seams-stub", host: "host.mjs", provides: [] }] }),
  );
  writeFileSync(join(app, "seams-stub", "host.mjs"), SEAMS_STUB);
  const lines = [];
  for (const template of ["search-source", "clipboard-action"]) {
    const { options } = generate({ name: `seam-${template}`, template });
    const built = await build(options.dir, { outDir: join(options.dir, "build", "package") });
    lines.push(`- id: ${template}\n  source: dev\n  path: ${JSON.stringify(built.outDir)}`);
  }
  writeFileSync(join(data, "plugins.yml"), `${lines.join("\n")}\n`);
  const host = await startHost({ dir: data, builtins: app });
  cleanup.push(() => host.stop());
  await host.settle();
  for (const id of ["search-source", "clipboard-action"]) assert.equal(host.status().find((entry) => entry.id === id)?.state, "running", JSON.stringify(host.status(), null, 2));
  const { sources, actions } = globalThis.seamsStub;
  assert.deepEqual(sources.map((spec) => spec.id), ["seam-search-source"]);
  assert.deepEqual(actions.map((spec) => spec.id), ["join-lines"]);
  assert.ok((await sources[0].items({ locale: "en" })).every((item) => typeof item.copy === "string"));
});

test("asked without --template, the author picks a template by number or by name", async () => {
  assert.equal(templateChoice(""), "island");
  assert.equal(templateChoice("2"), TEMPLATES[1]);
  assert.equal(templateChoice("clipboard-action"), "clipboard-action");
  assert.equal(templateChoice("9"), null);
  assert.equal(templateChoice("widget"), null);

  const cwd = tempDir("ask");
  const answers = ["ann", "picked", "nope", String(TEMPLATES.indexOf("search-source") + 1), "", ""];
  const lines = [];
  const io = { cwd, interactive: true, log: (text) => lines.push(text), ask: async () => answers.shift() ?? "" };
  assert.equal(await main([], io), 0);
  assert.equal(answers.length, 0);
  assert.match(lines.join("\n"), /1\. island/);
  assert.match(lines.join("\n"), /统一搜索/);
  assert.match(lines.join("\n"), /one of island, command/);
  const pkg = JSON.parse(readFileSync(join(cwd, "picked", "package.json"), "utf8"));
  assert.deepEqual(pkg.fuyu.inject.optional, ["search.sources"]);

  const flagged = tempDir("flag");
  const asked = [];
  const quiet = { cwd: flagged, interactive: true, log: () => {}, ask: async (question) => (asked.push(question), question.startsWith("GitHub") ? "ann" : "") };
  assert.equal(await main(["--template", "command", "--name", "flag"], quiet), 0);
  assert.equal(asked.some((question) => question.startsWith("Pick one")), false, "--template skips the question");
});
