import { defineService } from "../define.mjs";

export const approvalsV1 = defineService("approvals/v1", {
  methods: { list: true, decide: true, permission: true, attend: true, submit: { timeoutMs: 135_000 } },
  events: { arrived: true, closed: true },
});
