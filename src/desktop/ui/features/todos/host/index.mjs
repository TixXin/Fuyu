import { todosV1 } from "@fuyu/plugin-services";
import { onKernelNotice } from "../../plugin-kernel/host/noticesHost.mjs";
import { METHODS, fromAnswer, fromRust, paramsOf } from "./answers.mjs";
import { createChangeRelay } from "./changes.mjs";
import { attachTodoFocusTimer } from "./focusTimer.mjs";
import { attachHolidaySync } from "./holidaySync.mjs";
import { registerTodoScreenshotActions } from "./screenshotActions.mjs";
import { todoSearchSource } from "./searchSource.mjs";

export const name = "todos";

export { METHODS, fromAnswer, fromRust, paramsOf };

export function apply(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`todos.${method}`, paramsOf(params)).catch((error) => {
      throw fromRust(error);
    });

  const provider = ctx.services.provide(todosV1, {
    list: (params) => call("list", params),
    days: (params) => call("days", params),
    add: (params) => call("add", params),
    update: (params) => call("update", params),
    remove: (params) => call("remove", params),
    note: (params) => call("note", params),
    setNote: (params) => call("setNote", params),
  });
  onKernelNotice(
    ctx,
    "todos.changed",
    createChangeRelay({ emit: (change) => provider.emit("changed", change), schedule: (run, ms) => ctx.setTimeout(run, ms) }),
  );
  ctx.inject(["search.sources"], (inner) => {
    inner.searchSources.register(todoSearchSource(call));
  });
  ctx.inject(["screenshot.actions"], (inner) => {
    const actions = inner.screenshotActions;
    if (actions && typeof actions.register === "function") registerTodoScreenshotActions(actions, call);
  });
  attachTodoFocusTimer(ctx);
  attachHolidaySync(ctx);
}
