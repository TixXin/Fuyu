import type { ServiceDefinition } from "../define.mjs";

export type AskOpenParams = {
  /** Text to put in the question box; at most 4000 characters, the rest is cut off. */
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
