import { checkAction } from "../src/actions/index.mjs";

export const marketAction = (over = {}) => ({
  format: 1,
  id: "@someone/summarize-to-todo",
  version: "1.0.0",
  title: { "zh-CN": "总结成待办", en: "Summarize to to-do" },
  description: { "zh-CN": "把选中的文字总结成一句话，加到今天的待办", en: "Summarize the selection into one line and add it to today's to-dos" },
  icon: "list-plus",
  keywords: ["待办", "总结", "todo", "summary"],
  engines: { fuyu: ">=0.8.0" },
  accepts: { input: "text", minLength: 20 },
  surfaces: ["selection", "clipboard", "search"],
  steps: [
    { id: "sum", type: "ai", task: "summarize", text: "{{input}}" },
    { type: "todo", title: "{{steps.sum}}", note: "{{input}}" },
    { type: "show", text: { "zh-CN": "已加到今天：{{steps.sum}}", en: "Added: {{steps.sum}}" } },
  ],
  ...over,
});

export const localAction = (over = {}) => ({
  format: 1,
  id: "local/a1b2c3d4",
  title: "Mine",
  accepts: { input: "text" },
  steps: [{ type: "copy", text: "{{input}}" }],
  ...over,
});

export const withSteps = (steps, over = {}) => localAction({ steps, ...over });

export const errorPaths = (doc, options) => checkAction(doc, options).errors.map((problem) => problem.path);
export const warningPaths = (doc, options) => checkAction(doc, options).warnings.map((problem) => problem.path);
export const messages = (doc) => checkAction(doc).errors.map((problem) => `${problem.path}: ${problem.message}`);
export const stepErrors = (step, over) => errorPaths(withSteps([{ id: "src", type: "transform", op: "trim", text: "{{input}}" }, step], over));
