type RemoteApprovalText = {
  remoteApprovalFailed: (reason: string) => string;
  remoteOpensslMissing: string;
  remoteHooksOutdated: string;
  remoteClockOff: string;
};

const OPENSSL_MISSING = "openssl was not found on the remote host";
const HOOKS_OUTDATED = "The approval hooks on the remote host are outdated";
const CLOCK_OFF = "The clock on the remote host is more than 5 minutes off";

export function remoteApprovalText(text: RemoteApprovalText, reason: string) {
  if (reason === OPENSSL_MISSING) return text.remoteOpensslMissing;
  if (reason === HOOKS_OUTDATED) return text.remoteHooksOutdated;
  if (reason === CLOCK_OFF) return text.remoteClockOff;
  return text.remoteApprovalFailed(reason);
}
