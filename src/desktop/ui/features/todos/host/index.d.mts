import type { Context } from "@fuyu/plugin-base";

export { METHODS, fromAnswer, fromRust, paramsOf } from "./answers.mjs";
export const name: "todos";
export function apply(ctx: Context): void;
