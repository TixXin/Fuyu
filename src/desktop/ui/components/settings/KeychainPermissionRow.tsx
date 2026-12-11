import { SettingsLinkButton } from "./SettingsLinkButton";
import { SettingsRow } from "./SettingsRow";
import { useErrorText, useTranslation } from "../../i18n";
import { describeKeychainItem } from "../../lib/system-permissions/keychainLabels";
import { useKeychainAccess } from "../../lib/system-permissions/useKeychainAccess";

export function KeychainPermissionRow() {
  const t = useTranslation();
  const text = t.settings.permissions;
  const errorText = useErrorText();
  const { access, approving, progress, error, approve } = useKeychainAccess();
  if (!access && !error) return null;
  const waiting = access?.needsApproval ?? 0;
  const status = progress
    ? text.keychain.progress(progress.index, progress.total, describeKeychainItem(t, progress.kind, progress.detail))
    : approving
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
