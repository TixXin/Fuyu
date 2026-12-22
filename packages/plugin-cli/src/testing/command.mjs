import { statSync } from "node:fs";
import { resolve } from "node:path";
import { readConfig } from "../config-file.mjs";
import { UsageError } from "../errors.mjs";
import { runTests } from "./run.mjs";

export const TEST_COMMAND = Object.freeze({
  help: [
    "  test [folder] [files] Build the plugin into build/test/, compile its tests (tests/**/*.test.ts,",
    "                       .tsx, .mts, .js, .mjs) and run them with node --test; createTestHost()",
    "                       from fuyu-plugin/testing loads that build. Files run only those tests",
    "    --name <pattern>     only tests whose name matches (node --test-name-pattern)",
    "    --reporter <name>    node's test reporter: spec (default), tap, dot, junit, lcov",
    "    --config, --official as for build",
  ],
  options: { name: { type: "string" }, reporter: { type: "string" }, config: { type: "string" }, official: { type: "boolean" } },
  async run({ values, positionals }, io, out) {
    const [folder = ".", ...files] = positionals;
    if (statSync(resolve(io.cwd, folder), { throwIfNoEntry: false })?.isFile()) throw new UsageError(`the plugin's folder comes before the test files: fuyu-plugin test . ${positionals.join(" ")}`);
    const nodeArgs = [`--test-reporter=${values.reporter ?? "spec"}`, ...(values.name ? [`--test-name-pattern=${values.name}`] : [])];
    const result = await runTests(resolve(io.cwd, folder), {
      files,
      cwd: io.cwd,
      env: io.env,
      nodeArgs,
      buildOptions: { ...readConfig(values.config, io.cwd), official: Boolean(values.official) },
      stdout: io.stdout,
      stderr: io.stderr,
      onBuilt: (built) => built.warnings.forEach(out.warn),
    });
    return result.code === 0 ? 0 : 1;
  },
});
