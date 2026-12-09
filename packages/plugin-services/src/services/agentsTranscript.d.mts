import type { ServiceDefinition } from "../define.mjs";
import type { TranscriptBlock, TranscriptMessage, TranscriptTail, TranscriptWatch } from "../generated/rust.mjs";

export type { TranscriptBlock, TranscriptMessage, TranscriptTail, TranscriptWatch } from "../generated/rust.mjs";

export type TranscriptTailParams = {
  provider: string;
  sessionId: string;
  limit?: number;
  cursor?: string;
};

export type TranscriptSubscribeParams = {
  provider: string;
  sessionId: string;
  cursor?: string;
};

export type TranscriptUnsubscribeParams = {
  provider: string;
  sessionId: string;
};

export type TranscriptAppendedEvent = {
  provider: string;
  sessionId: string;
  messages: TranscriptMessage[];
  nextCursor: string | null;
};

export type AgentsTranscriptMethods = {
  tail(params: TranscriptTailParams): TranscriptTail;
  subscribe(params: TranscriptSubscribeParams): TranscriptWatch;
  unsubscribe(params: TranscriptUnsubscribeParams): TranscriptWatch;
};

export type AgentsTranscriptEvents = {
  appended: TranscriptAppendedEvent;
};

/** @since 0.3.17-beta.2 */
export const agentsTranscriptV1: ServiceDefinition<AgentsTranscriptMethods, AgentsTranscriptEvents, {}>;
