import { useRef, useState, type ChangeEvent } from "react";
import { Download, Upload } from "lucide-react";
import { SettingsAdvanced } from "../../components/settings/SettingsAdvanced";
import { SettingsChoice } from "../../components/settings/SettingsChoice";
import { SettingsConfirmBar } from "../../components/settings/SettingsInlineConfirm";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useErrorText, useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { exportClipboardHistory, importClipboardHistory, revealExportedFile, type ClipboardHistorySettings, type ClipboardHistoryStorage } from "./api";

type Status = { kind: "exported"; path: string } | { kind: "imported"; items: number; snippets: number } | { kind: "error"; message: string } | null;

export function ClipboardTransferSettings({ clipboardSettings, onChange }: {
  clipboardSettings: ClipboardHistorySettings;
  onChange: (patch: Partial<ClipboardHistorySettings>) => void;
}) {
  const t = useTranslation();
  const errorText = useErrorText();
  const text = t.settings.clipboard.transfer;
  const [status, setStatus] = useState<Status>(null);
  const [busy, setBusy] = useState(false);
  const [confirmJson, setConfirmJson] = useState(false);
  const pickStorage = (storage: ClipboardHistoryStorage) => {
    if (storage === "json" && (clipboardSettings.storage ?? "sqlite") !== "json") {
      setConfirmJson(true);
      return;
    }
    setConfirmJson(false);
    onChange({ storage });
  };
  const fileInput = useRef<HTMLInputElement | null>(null);

  const exportNow = () => {
    setBusy(true);
    void exportClipboardHistory()
      .then((path) => setStatus({ kind: "exported", path }))
      .catch((error: unknown) => setStatus({ kind: "error", message: errorText(error) }))
      .finally(() => setBusy(false));
  };

  const importFile = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = "";
    if (!file) return;
    setBusy(true);
    try {
      const report = await importClipboardHistory(await file.text());
      setStatus({ kind: "imported", ...report });
    } catch (error) {
      setStatus({ kind: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <SettingsGroup title={text.title}>
      <SettingsAdvanced label={t.settings.clipboard.transferSummary}>
        <SettingsRow
          title={text.export}
          description={text.exportHint}
          control={
            <SettingsLinkButton onClick={exportNow} disabled={busy}>
              <Download size={13} strokeWidth={2.2} aria-hidden="true" />
              {text.exportAction}
            </SettingsLinkButton>
          }
        />
        <SettingsRow
          title={text.import}
          description={text.importHint}
          control={
            <>
              <SettingsLinkButton onClick={() => fileInput.current?.click()} disabled={busy}>
                <Upload size={13} strokeWidth={2.2} aria-hidden="true" />
                {text.importAction}
              </SettingsLinkButton>
              <input ref={fileInput} hidden type="file" accept=".json,application/json" aria-label={text.import} onChange={(event) => void importFile(event)} />
            </>
          }
        />
        <SettingsRow
          title={text.storage}
          description={text.storageHint}
          control={
            <SettingsChoice<ClipboardHistoryStorage>
              value={clipboardSettings.storage ?? "sqlite"}
              ariaLabel={text.storage}
              options={[
                { value: "sqlite", label: text.storageOptions.sqlite },
                { value: "json", label: text.storageOptions.json },
              ]}
              onChange={pickStorage}
            />
          }
        />
        {confirmJson && (
          <SettingsConfirmBar
            message={text.storageConfirm}
            confirmLabel={text.storageConfirmAction}
            onCancel={() => setConfirmJson(false)}
            onConfirm={() => {
              setConfirmJson(false);
              onChange({ storage: "json" });
            }}
          />
        )}
        {status && (
          <SettingsRow
            searchable={false}
            title={status.kind === "error" ? text.failed : status.kind === "exported" ? text.exported : text.imported(status.items, status.snippets)}
            description={status.kind === "error" ? status.message : status.kind === "exported" ? status.path : undefined}
            control={status.kind === "exported" && (
              <SettingsLinkButton onClick={() => void revealExportedFile(status.path)}>{isMacOS ? text.showMac : text.show}</SettingsLinkButton>
            )}
          />
        )}
      </SettingsAdvanced>
    </SettingsGroup>
  );
}
