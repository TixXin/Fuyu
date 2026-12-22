import type { ServiceDefinition } from "../define.mjs";

export type AskOpenParams = {
  /** Text to put in the question box; at most 20000 characters, the rest is cut off (4000 before 0.4.1). Fuyu asks the user to shorten a question over 12000 before sending it. */
  text?: string;
};

export type AskMethods = {
  open(params: AskOpenParams): { opened: true };
};

export type AskEvents = {
  open: { text: string };
};

/** @since 0.3.15-beta.3 */
export const askV1: ServiceDefinition<AskMethods, AskEvents, {}>;
