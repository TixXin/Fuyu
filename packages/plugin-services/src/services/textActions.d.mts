import type { ServiceDefinition } from "../define.mjs";

export type TextActionsLocale = "zh" | "en";

export type TextActionsOpenParams = {
  /** The text the action bar works on; at most 20000 characters, the rest is cut off. */
  text?: string;
};

export type TextActionInfo = {
  /** The clipboard action's id, as the plugin registered it. */
  id: string;
  label: string;
  note: string | null;
  icon: string;
};

export type TextActionRunResult = {
  /** Text the action returned, shown under the action bar; `null` when it returned nothing. */
  text: string | null;
};

export type TextActionsMethods = {
  open(params: TextActionsOpenParams): { opened: true };
  /** Plugin actions registered with `clipboardActions.register({ surfaces: ["selection"] })` whose `match` accepts this text. */
  actions(params: { text: string; locale?: TextActionsLocale }): { actions: TextActionInfo[] };
  run(params: { id: string; text: string; locale?: TextActionsLocale }): TextActionRunResult;
};

export type TextActionsEvents = {
  /** `unsaved` is set when the selection was not copied because the clipboard could not be saved first; `text` is empty then. */
  open: { text: string; unsaved?: boolean };
};

export type TextActionsErrorCode = "bad-params" | "not-found" | "failed";

/** @since 0.3.15-beta.3 */
export const textActionsV1: ServiceDefinition<TextActionsMethods, TextActionsEvents, {}>;
