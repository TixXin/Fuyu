import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { RotateCcw } from "lucide-react";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { useDevBuild } from "../../lib/platform";
import type { UpdateBackup } from "../../lib/settings-backup/api";
import { lostSettingsComeBack, settingsLostIn, type SettingLostInOlderVersion } from "./olderVersionSettings";
import { PROJECT_REPO_URL } from "./projectLinks";
import { isPrerelease } from "./storage";
import { useDownloadSource } from "./useDownloadSource";
import { useOpenInBrowser } from "./useOpenInBrowser";
import { getUpdateState, rollbackToVersion, subscribeToUpdate } from "./updaterController";
import "./UpdatePanel.css";
import "./VersionRollback.css";

export function VersionRollbackCard({
  targetVersion,
  currentVersion,
  matchingBackup,
  embedded = false,
  onCancel,
}: {
  targetVersion: string;
  currentVersion: string;
  matchingBackup: UpdateBackup | null;
  embedded?: boolean;
  onCancel: () => void;
}) {
  const t = useTranslation();
  const { locale } = useLocale();
  const errorText = useErrorText();
  const text = t.settings.project.update.rollback;
  const updateText = t.settings.project.update;
  const state = useSyncExternalStore(subscribeToUpdate, getUpdateState);
  const devBuild = useDevBuild();
  const downloadSource = useDownloadSource();
  const releasePage = useOpenInBrowser();

  const offerSwitchStable = state.channel === "beta" && !isPrerelease(targetVersion);
  const [restoreBackup, setRestoreBackup] = useState(matchingBackup !== null);
  const [switchToStable, setSwitchToStable] = useState(offerSwitchStable);
  const [devBlocked, setDevBlocked] = useState(false);
  const lostSettings = useMemo(() => settingsLostIn(targetVersion), [targetVersion]);

  useEffect(() => {
    setRestoreBackup(matchingBackup !== null);
    setDevBlocked(false);
  }, [matchingBackup, targetVersion]);

  useEffect(() => {
    setSwitchToStable(offerSwitchStable);
  }, [offerSwitchStable, targetVersion]);

  const busy = state.stage === "checking" || state.stage === "downloading" || state.stage === "installing" || state.stage === "done";
  const activeRollback = state.operation === "rollback" && state.nextVersion === targetVersion;
  const percent = state.total > 0 ? Math.min(100, Math.round((state.downloaded / state.total) * 100)) : null;
  const backupTime = matchingBackup
    ? new Date(matchingBackup.createdAt).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" })
    : "";

  const start = (skipBackup = false) => {
    if (devBuild || state.stage === "disabled") {
      setDevBlocked(true);
      return;
    }
    setDevBlocked(false);
    void rollbackToVersion(targetVersion, {
      restoreBackupId: restoreBackup && matchingBackup ? matchingBackup.id : null,
      switchToStable: offerSwitchStable && switchToStable,
      skipBackup,
    });
  };

  const lostText = (setting: SettingLostInOlderVersion) =>
    setting === "notFullscreen" && !lostSettingsComeBack(targetVersion, false, [setting]) ? text.notFullscreenGone : text.lostSetting[setting];

  const panelClass = embedded ? "version-rollback__panel version-rollback__panel--embedded" : "version-rollback__panel";

  const lostNotice = lostSettings.length > 0 && (
    <div className="version-rollback__detail version-rollback__lost">
      <p>{text.lostSettings(targetVersion)}</p>
      <ul>
        {lostSettings.map((setting) => <li key={setting}>{lostText(setting)}</li>)}
      </ul>
      {lostSettingsComeBack(targetVersion, !state.portable && restoreBackup && matchingBackup !== null, lostSettings) && <p>{text.lostSettingsComeBack}</p>}
    </div>
  );

  if (state.portable) {
    return (
      <div className={panelClass} role="region" aria-label={text.confirmTitle(currentVersion, targetVersion)}>
        <p className="version-rollback__title">{text.confirmTitle(currentVersion, targetVersion)}</p>
        <p className="version-rollback__detail">{text.portableHint(targetVersion)}</p>
        {lostNotice}
        {releasePage.failed && <p className="version-rollback__error" role="alert">{t.settings.project.openFailed}</p>}
        <div className="version-rollback__actions">
          <SettingsLinkButton onClick={onCancel}>{t.common.cancel}</SettingsLinkButton>
          <a
            className="update-status__button update-status__button--primary"
            href={`${PROJECT_REPO_URL}/releases/tag/v${targetVersion}`}
            target="_blank"
            rel="noopener noreferrer"
            onClick={releasePage.onClick}
          >
            {text.portableDownload(targetVersion)}
          </a>
        </div>
      </div>
    );
  }

  return (
    <div className={panelClass} role="region" aria-label={text.confirmTitle(currentVersion, targetVersion)}>
      <p className="version-rollback__title">{text.confirmTitle(currentVersion, targetVersion)}</p>
      <p className="version-rollback__detail">{text.skipNotice(currentVersion)}</p>
      {lostNotice}
      {(matchingBackup !== null || offerSwitchStable) && (
        <div className="version-rollback__options">
          {matchingBackup !== null && (
            <label className="version-rollback__option">
              <input
                type="checkbox"
                checked={restoreBackup}
                disabled={busy}
                onChange={(event) => setRestoreBackup(event.target.checked)}
              />
              <span className="version-rollback__option-label">{text.restoreBackup(backupTime)}</span>
              <span className="version-rollback__option-hint">{text.restoreBackupHint}</span>
            </label>
          )}
          {offerSwitchStable && (
            <label className="version-rollback__option">
              <input
                type="checkbox"
                checked={switchToStable}
                disabled={busy}
                onChange={(event) => setSwitchToStable(event.target.checked)}
              />
              <span className="version-rollback__option-label">{text.switchStable}</span>
              <span className="version-rollback__option-hint">{text.switchStableHint}</span>
            </label>
          )}
        </div>
      )}
      {activeRollback && (state.stage === "downloading" || state.stage === "installing" || state.stage === "done") && (
        <div className="version-rollback__progress">
          <p className="version-rollback__status" role="status">
            {state.stage === "downloading"
              ? (percent === null ? text.downloadingUnknown : text.downloading(percent))
              : state.stage === "installing" ? text.installing : text.done}
            {downloadSource ? ` · ${updateText.downloadSource(downloadSource)}` : ""}
          </p>
          {(state.stage === "downloading" || state.stage === "installing") && (
            <div
              className={percent === null ? "update-status__track update-status__track--unknown" : "update-status__track"}
              role="progressbar"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={percent ?? undefined}
            >
              <span className="update-status__fill" style={percent === null ? undefined : { transform: `scaleX(${percent / 100})` }} />
            </div>
          )}
        </div>
      )}
      {devBlocked && (
        <p className="version-rollback__error" role="status">{text.devNotice}</p>
      )}
      {state.commandError !== null && (
        <p className="version-rollback__error" role="alert">{errorText(state.commandError)}</p>
      )}
      <div className="version-rollback__actions">
        <SettingsLinkButton disabled={busy} onClick={onCancel}>{t.common.cancel}</SettingsLinkButton>
        {state.backupFailed === targetVersion ? (
          <SettingsLinkButton tone="danger" disabled={busy} onClick={() => start(true)}>
            {text.rollbackAnywayAction}
          </SettingsLinkButton>
        ) : (
          <SettingsLinkButton tone="danger" disabled={busy} onClick={() => start(false)}>
            <RotateCcw size={13} strokeWidth={2.2} aria-hidden="true" />
            {text.startAction}
          </SettingsLinkButton>
        )}
      </div>
    </div>
  );
}
