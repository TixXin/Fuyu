import tseslint from "typescript-eslint";
import fuyu from "@fuyu/plugin-cli/eslint";

export default tseslint.config(
  { ignores: ["build/**", "dist/**", "node_modules/**"] },
  {
    files: ["**/*.{ts,tsx,mts,js,jsx,mjs}"],
    extends: [tseslint.configs.recommended],
    rules: { "@typescript-eslint/no-unused-vars": ["error", { ignoreRestSiblings: true }] },
  },
  ...fuyu.configs.recommended,
);
