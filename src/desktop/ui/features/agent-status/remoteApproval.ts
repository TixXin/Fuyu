type RemoteApprovalText = {
  remoteApprovalFailed: (reason: string) => string;
  remoteOpensslMissing: string;
  remoteHooksOutdated: string;
};

const OPENSSL_MISSING = "openssl was not found on the remote host";
const HOOKS_OUTDATED = "The approval hooks on the remote host are outdated";

export function remoteApprovalText(text: RemoteApprovalText, reason: string) {
  if (reason === OPENSSL_MISSING) return text.remoteOpensslMissing;
  if (reason === HOOKS_OUTDATED) return text.remoteHooksOutdated;
  return text.remoteApprovalFailed(reason);
}
