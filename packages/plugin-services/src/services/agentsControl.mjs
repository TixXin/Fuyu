import { defineService } from "../define.mjs";

export const agentsControlV1 = defineService("agents.control/v1", {
  methods: {
    capabilities: { timeoutMs: 10_000 },
    sendPrompt: { timeoutMs: 30_000 },
    interrupt: { timeoutMs: 10_000 },
    slashCommands: { timeoutMs: 5_000 },
    listAdapters: { timeoutMs: 5_000 },
    newSessionOptions: { timeoutMs: 10_000 },
    startSession: { timeoutMs: 25_000 },
    forgetDevice: { timeoutMs: 5_000 },
    newSessionLog: { timeoutMs: 5_000 },
  },
  events: {
    changed: true,
  },
});
