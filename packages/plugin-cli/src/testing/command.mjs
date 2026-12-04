import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { runTests } from "./run.mjs";

const CONFIG_KEYS = ["shared", "hostExternal", "appModules", "packageDepth", "nodeTarget", "browserTarget"];

function buildConfig(file, cwd) {
  if (!file) return {};
  const config = JSON.parse(readFileSync(resolve(cwd, file), "utf8"));
  if (!config || typeof config !== "object" || Array.isArray(config)) throw new Error(`${file} must hold a JSON object`);
  return Object.fromEntries(Object.entries(config).filter(([key]) => CONFIG_KEYS.includes(key)));
}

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
    const nodeArgs = [`--test-reporter=${values.reporter ?? "spec"}`, ...(values.name ? [`--test-name-pattern=${values.name}`] : [])];
    const result = await runTests(resolve(io.cwd, folder), {
      files,
      cwd: io.cwd,
      env: io.env,
      nodeArgs,
      buildOptions: { ...buildConfig(values.config, io.cwd), official: Boolean(values.official) },
      stdout: io.stdout,
      stderr: io.stderr,
      onBuilt: (built) => built.warnings.forEach(out.warn),
    });
    return result.code === 0 ? 0 : 1;
  },
});
