import { SettingsLinkButton } from "./SettingsLinkButton";
import { SettingsRow } from "./SettingsRow";
import { useErrorText, useTranslation } from "../../i18n";
import { useKeychainAccess } from "../../lib/system-permissions/useKeychainAccess";

export function KeychainPermissionRow() {
  const text = useTranslation().settings.permissions;
  const errorText = useErrorText();
  const { access, approving, error, approve } = useKeychainAccess();
  if (!access && !error) return null;
  const waiting = access?.needsApproval ?? 0;
  const status = approving
    ? text.keychain.approving
    : error
      ? errorText(error)
      : waiting > 0
        ? text.keychain.waiting(waiting)
        : text.granted;
  return (
    <SettingsRow
      title={text.keychain.title}
      hint={text.keychain.hint}
      description={status}
      control={
        waiting > 0 || approving ? (
          <SettingsLinkButton disabled={approving} onClick={approve}>{text.keychain.approve}</SettingsLinkButton>
        ) : null
      }
    />
  );
}
