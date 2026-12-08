import { defineService } from "../define.mjs";

export const approvalsV1 = defineService("approvals/v1", {
  methods: { list: true, decide: true, permission: true },
  events: { arrived: true, closed: true },
});
