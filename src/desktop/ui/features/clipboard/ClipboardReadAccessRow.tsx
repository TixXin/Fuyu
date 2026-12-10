import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import { openPasteboardSettings } from "../../lib/system-permissions/api";
import { usePasteboardAccess } from "./usePasteboardAccess";

export function ClipboardReadAccessRow() {
  const text = useTranslation().clipboardPrivacy;
  const access = usePasteboardAccess();
  if (!access) return null;
  const state = access === "default" ? "ask" : access;
  const open = () => void openPasteboardSettings().catch((error: unknown) => console.error("Failed to open the clipboard privacy settings", error));
  return (
    <SettingsRow
      title={text.readAccess}
      description={text.readAccessState[state]}
      control={<SettingsLinkButton tone={state === "deny" ? "danger" : "accent"} onClick={open}>{text.openPasteboardSettings}</SettingsLinkButton>}
    />
  );
}
