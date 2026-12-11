import { defineService } from "../define.mjs";

export const MCP_CLIENT_ERROR_CODES = Object.freeze(["forbidden", "permission-undeclared", "not-granted", "bad-params", "connect-failed", "mcp-error", "timeout", "canceled"]);

export const mcpClientV1 = defineService("mcp.client/v1", {
  methods: {
    servers: { timeoutMs: 60_000 },
    call: { timeoutMs: 300_000, progress: true },
  },
  events: { changed: true },
});
