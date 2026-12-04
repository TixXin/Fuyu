import { CLEANUP_RULE_NAMES, cleanupRules } from "./cleanup.mjs";
import { SENSITIVE_RULE, sensitiveRule } from "./sensitive.mjs";

export const FILES = Object.freeze(["**/*.{js,mjs,cjs,jsx,ts,mts,cts,tsx}"]);
export const TEST_FILES = Object.freeze(["tests/**", "test/**", "**/*.test.*", "**/*.spec.*"]);

export const rules = Object.freeze({ ...cleanupRules, [SENSITIVE_RULE]: sensitiveRule });

const plugin = { meta: { name: "fuyu-plugin/eslint" }, rules, configs: {} };

plugin.configs.recommended = [
  {
    name: "fuyu/recommended",
    files: [...FILES],
    plugins: { fuyu: plugin },
    rules: { [`fuyu/${SENSITIVE_RULE}`]: "warn" },
  },
  {
    name: "fuyu/recommended/plugin-code",
    files: [...FILES],
    ignores: [...TEST_FILES],
    rules: Object.fromEntries(CLEANUP_RULE_NAMES.map((name) => [`fuyu/${name}`, "error"])),
  },
];

export const configs = plugin.configs;
export default plugin;
