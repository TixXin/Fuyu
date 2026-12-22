import {
  AlertTriangle,
  CircleCheck,
  CloudOff,
  FolderX,
  LoaderCircle,
  LockKeyhole,
  RefreshCw,
  ShieldAlert,
} from "lucide-react";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import type { SyncPhase, SyncStatus } from "./api";
import { activeSyncBackend, isSyncActive } from "./syncState";

type Tone = "muted" | "ok" | "busy" | "warn" | "error";

const PHASE_TONES: Record<SyncPhase, Tone> = {
  off: "muted",
  idle: "ok",
  syncing: "busy",
  folderMissing: "warn",
  needsConfirm: "warn",
  newerVersion: "warn",
  locked: "warn",
  error: "error",
};

function PhaseIcon({ phase, isWebdav }: { phase: SyncPhase; isWebdav: boolean }) {
  const props = { size: 19, strokeWidth: 1.8, "aria-hidden": true } as const;
  if (phase === "syncing") return <LoaderCircle className="sync-status__spinner" {...props} />;
  if (phase === "idle") return <CircleCheck {...props} />;
  if (phase === "locked") return <LockKeyhole {...props} />;
  if (phase === "folderMissing") return isWebdav ? <CloudOff {...props} /> : <FolderX {...props} />;
  if (phase === "needsConfirm") return <ShieldAlert {...props} />;
  if (phase === "newerVersion" || phase === "error") return <AlertTriangle {...props} />;
  return <CloudOff {...props} />;
}

export function SyncStatusSection({
  status,
  busy,
  actionError,
  managing,
  onSyncNow,
  onConfirmDeletions,
  onStopSync,
  onManage,
}: {
  status: SyncStatus;
  busy: boolean;
  actionError: unknown;
  managing: boolean;
  onSyncNow: () => void;
  onConfirmDeletions: () => void;
  onStopSync: () => void;
  onManage: () => void;
}) {
  const t = useTranslation();
  const { locale } = useLocale();
  const errorText = useErrorText();
  const text = t.sync;
  const backendKind = activeSyncBackend(status);
  const isWebdav = backendKind === "webdav";
  const isLan = backendKind === "lan";
  const active = isSyncActive(status);
  const phaseCopy = isWebdav && status.phase === "folderMissing"
    ? text.status.webdavUnavailable
    : isWebdav && status.phase === "error"
      ? text.status.webdavError
      : text.status.phases[status.phase];
  const tone = PHASE_TONES[status.phase];
  const formattedLast = status.lastSyncAt
    ? text.status.lastSynced(new Date(status.lastSyncAt).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" }))
    : active ? text.status.neverSynced : null;
  const location = isLan ? null : isWebdav ? status.webdav?.url ?? null : status.folder;
  const confirm = status.confirm;
  const encryptionRemoved = confirm?.reason === "encryptionRemoved";
  const encrypted = !encryptionRemoved && (status.encryption?.state ?? "off") !== "off";
  const errorDetail = actionError !== null
    ? errorText(actionError)
    : status.error != null
      ? errorText(status.error)
      : status.lastError;
  const confirmSummary = confirm
    ? encryptionRemoved
      ? text.confirm.encryptionRemoved
      : confirm.reason === "remoteCleared"
      ? text.confirm.remoteCleared
      : text.confirm.manyDeletions(
          confirm.category ? text.categories.items[confirm.category].title : "",
          confirm.removed,
          confirm.total,
        )
    : null;

  return (
    <SettingsGroup title={text.status.groupTitle}>
      <div className={`sync-status sync-status--${tone}`}>
        <div className="sync-status__row">
          <span className="sync-status__icon">
            <PhaseIcon phase={status.phase} isWebdav={isWebdav} />
          </span>
          <div className="sync-status__copy" role={tone === "error" ? "alert" : "status"}>
            <strong>{phaseCopy.headline}</strong>
            <span>{phaseCopy.hint}</span>
            <span className="sync-status__meta sync-status__facts">
              {formattedLast ? <span>{formattedLast}</span> : null}
              {status.devices.length > 0 ? <span>{text.status.devices(status.devices.length)}</span> : null}
              {location ? <span className="sync-status__location" title={location}>{location}</span> : null}
              {active ? <span>{isLan ? text.status.lanLink : encrypted ? text.status.encrypted : text.status.notEncrypted}</span> : null}
            </span>
            {status.skippedFiles.length > 0 ? (
              <span className="sync-status__warn">{text.status.skippedFiles(status.skippedFiles.length)}</span>
            ) : null}
          </div>
          <div className="sync-status__actions">
            {active && status.phase !== "needsConfirm" ? (
              <button
                className="sync-status__button sync-status__button--primary"
                type="button"
                disabled={busy || status.phase === "syncing"}
                onClick={onSyncNow}
              >
                <RefreshCw size={14} strokeWidth={1.9} aria-hidden="true" />
                <span>{status.phase === "syncing" ? text.status.syncingAction : text.status.syncNow}</span>
              </button>
            ) : null}
            <button
              className="sync-status__button sync-status__manage"
              type="button"
              aria-expanded={managing}
              onClick={onManage}
            >
              <span>{managing ? text.status.manageDone : text.status.manage}</span>
            </button>
          </div>
        </div>

        {errorDetail ? (
          <p className="sync-status__error" role="alert">{errorDetail}</p>
        ) : null}

        {confirmSummary ? (
          <div className="sync-confirm" role="alertdialog" aria-label={encryptionRemoved ? text.confirm.encryptionRemovedTitle : text.confirm.title}>
            <div className="sync-confirm__body">
              <strong>{encryptionRemoved ? text.confirm.encryptionRemovedTitle : text.confirm.title}</strong>
              <p>{confirmSummary}</p>
              <span>{encryptionRemoved ? text.confirm.encryptionRemovedHint : text.confirm.hint}</span>
            </div>
            <div className="sync-confirm__actions">
              <SettingsLinkButton tone="danger" disabled={busy} onClick={onStopSync}>
                {text.confirm.stopSync}
              </SettingsLinkButton>
              <button
                className="sync-status__button sync-status__button--primary"
                type="button"
                disabled={busy}
                onClick={onConfirmDeletions}
              >
                {encryptionRemoved ? text.confirm.encryptionRemovedApprove : text.confirm.approve}
              </button>
            </div>
          </div>
        ) : null}
      </div>
    </SettingsGroup>
  );
}
