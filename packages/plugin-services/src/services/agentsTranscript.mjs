import { defineService } from "../define.mjs";

export const agentsTranscriptV1 = defineService("agents.transcript/v1", {
  methods: { tail: true, subscribe: true, unsubscribe: true, toolOutput: true },
  events: { appended: true, stream: true },
});
