import assert from "node:assert/strict";
import test from "node:test";
import { remoteApprovalText } from "../../../src/desktop/ui/features/agent-status/remoteApproval.ts";

const text = { remoteApprovalFailed: (reason) => `failed: ${reason}`, remoteOpensslMissing: "install openssl", remoteHooksOutdated: "reconnect", remoteClockOff: "set the clock" };

test("a remote host without openssl, with outdated hooks or with a clock far off says what to do; other reasons are shown as they are", () => {
  assert.equal(remoteApprovalText(text, "openssl was not found on the remote host"), "install openssl");
  assert.equal(remoteApprovalText(text, "The approval hooks on the remote host are outdated"), "reconnect");
  assert.equal(remoteApprovalText(text, "The clock on the remote host is more than 5 minutes off"), "set the clock");
  assert.equal(remoteApprovalText(text, "port busy"), "failed: port busy");
});
