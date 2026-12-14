import type { ServiceDefinition } from "../define.mjs";
import type { ToolOutput, TranscriptBlock, TranscriptMessage, TranscriptTail, TranscriptWatch } from "../generated/rust.mjs";

export type { ToolEdit, ToolOutput, TranscriptBlock, TranscriptMessage, TranscriptTail, TranscriptWatch } from "../generated/rust.mjs";

export type TranscriptTailParams = {
  provider: string;
  sessionId: string;
  limit?: number;
  cursor?: string;
  before?: string;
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

export type TranscriptToolOutputParams = {
  provider: string;
  sessionId: string;
  callId: string;
  maxBytes?: number;
};

export type TranscriptAppendedEvent = {
  provider: string;
  sessionId: string;
  messages: TranscriptMessage[];
  nextCursor: string | null;
};

export type TranscriptStreamEvent = {
  provider: string;
  sessionId: string;
  streamId: string;
  phase: "delta" | "done" | "abort";
  seq: number;
  messageId?: string;
  role?: "assistant";
  text?: string;
  thinking?: string;
  mode?: "append" | "replace";
};

export type AgentsTranscriptMethods = {
  tail(params: TranscriptTailParams): TranscriptTail;
  subscribe(params: TranscriptSubscribeParams): TranscriptWatch;
  unsubscribe(params: TranscriptUnsubscribeParams): TranscriptWatch;
  toolOutput(params: TranscriptToolOutputParams): ToolOutput;
};

export type AgentsTranscriptEvents = {
  appended: TranscriptAppendedEvent;
  stream: TranscriptStreamEvent;
};

/** @since 0.3.17-beta.2 */
export const agentsTranscriptV1: ServiceDefinition<AgentsTranscriptMethods, AgentsTranscriptEvents, {}>;
