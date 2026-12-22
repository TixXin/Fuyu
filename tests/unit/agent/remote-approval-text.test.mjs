import assert from "node:assert/strict";
import test from "node:test";
import { remoteApprovalText } from "../../../src/desktop/ui/features/agent-status/remoteApproval.ts";

const text = { remoteApprovalFailed: (reason) => `failed: ${reason}`, remoteOpensslMissing: "install openssl", remoteHooksOutdated: "reconnect" };

test("a remote host without openssl or with outdated hooks says what to do; other reasons are shown as they are", () => {
  assert.equal(remoteApprovalText(text, "openssl was not found on the remote host"), "install openssl");
  assert.equal(remoteApprovalText(text, "The approval hooks on the remote host are outdated"), "reconnect");
  assert.equal(remoteApprovalText(text, "port busy"), "failed: port busy");
});
