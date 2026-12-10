import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { RotateCcw } from "lucide-react";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { useLocale, useTranslation } from "../../i18n";
import { useDevBuild } from "../../lib/platform";
import { listUpdateBackups, type UpdateBackup } from "../../lib/settings-backup/api";
import { BUNDLED_RELEASES } from "./bundledReleases";
import { findMatchingBackup, findPreviousVersionBackup, recentRollbackVersions } from "./rollback";
import { isPrerelease } from "./storage";
import { getUpdateState, subscribeToUpdate } from "./updaterController";
import { VersionRollbackCard } from "./VersionRollbackCard";
import "./VersionRollback.css";

export function VersionRollbackRow() {
  const t = useTranslation();
  const { locale } = useLocale();
  const text = t.settings.project.update.rollback;
  const state = useSyncExternalStore(subscribeToUpdate, getUpdateState);
  const devBuild = useDevBuild();
  const { stage, version } = state;
  const enabled = stage !== "disabled" || devBuild;

  const [backups, setBackups] = useState<UpdateBackup[]>([]);
  const [selected, setSelected] = useState<string>("");
  const [pickerOpen, setPickerOpen] = useState(false);
  const [confirmTarget, setConfirmTarget] = useState<string | null>(null);

  useEffect(() => {
    if (!enabled || !version) return;
    let alive = true;
    listUpdateBackups()
      .then((list) => { if (alive) setBackups(list.backups); })
      .catch(() => { if (alive) setBackups([]); });
    return () => { alive = false; };
  }, [enabled, version]);

  const previousBackup = useMemo(
    () => findPreviousVersionBackup(backups, version),
    [backups, version],
  );

  const candidates = useMemo(() => {
    const recent = recentRollbackVersions(BUNDLED_RELEASES, version);
    if (previousBackup && !recent.includes(previousBackup.fromVersion)) {
      return [previousBackup.fromVersion, ...recent];
    }
    return recent;
  }, [previousBackup, version]);

  const effectiveSelected = selected && candidates.includes(selected) ? selected : (candidates[0] ?? "");

  if (!enabled || !version || candidates.length === 0) return null;

  const busy = stage === "checking" || stage === "downloading" || stage === "installing" || stage === "done";
  const formatTime = (at: number) => new Date(at).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" });
  const optionLabel = (ver: string) => (isPrerelease(ver) ? `v${ver}` : `v${ver}${text.stableSuffix}`);
  const matchingBackup = confirmTarget ? findMatchingBackup(backups, confirmTarget) : null;

  return (
    <>
      <SettingsRow
        title={text.rowTitle}
        description={previousBackup ? text.rowHintPrevious(previousBackup.fromVersion, formatTime(previousBackup.createdAt)) : undefined}
        hint={previousBackup ? undefined : text.rowHintGeneric}
        control={
          previousBackup ? (
            <>
              <SettingsLinkButton
                tone="accent"
                disabled={busy}
                onClick={() => {
                  setPickerOpen(false);
                  setConfirmTarget(confirmTarget === previousBackup.fromVersion ? null : previousBackup.fromVersion);
                }}
              >
                <RotateCcw size={13} strokeWidth={2.2} aria-hidden="true" />
                {text.quickAction(previousBackup.fromVersion)}
              </SettingsLinkButton>
              {candidates.length > 1 && (
                <SettingsLinkButton
                  disabled={busy}
                  onClick={() => {
                    setPickerOpen((open) => !open);
                    setConfirmTarget(null);
                  }}
                >
                  {pickerOpen ? text.hideVersions : text.otherVersions}
                </SettingsLinkButton>
              )}
            </>
          ) : (
            <>
              <SettingsSelect
                value={effectiveSelected}
                options={candidates.map((ver) => ({ value: ver, label: optionLabel(ver) }))}
                ariaLabel={text.pickVersion}
                disabled={busy}
                onChange={(next) => {
                  setSelected(next);
                  setConfirmTarget(null);
                }}
              />
              <SettingsLinkButton
                tone="accent"
                disabled={busy || !effectiveSelected}
                onClick={() => setConfirmTarget(confirmTarget === effectiveSelected ? null : effectiveSelected)}
              >
                <RotateCcw size={13} strokeWidth={2.2} aria-hidden="true" />
                {text.pickAction}
              </SettingsLinkButton>
            </>
          )
        }
      />
      {previousBackup && pickerOpen && (
        <div className="version-rollback__picker">
          <SettingsSelect
            value={effectiveSelected}
            options={candidates.map((ver) => ({ value: ver, label: optionLabel(ver) }))}
            ariaLabel={text.pickVersion}
            disabled={busy}
            onChange={(next) => {
              setSelected(next);
              setConfirmTarget(null);
            }}
          />
          <SettingsLinkButton
            tone="accent"
            disabled={busy || !effectiveSelected}
            onClick={() => setConfirmTarget(effectiveSelected)}
          >
            <RotateCcw size={13} strokeWidth={2.2} aria-hidden="true" />
            {text.rollbackTo(effectiveSelected)}
          </SettingsLinkButton>
        </div>
      )}
      {confirmTarget && (
        <VersionRollbackCard
          targetVersion={confirmTarget}
          currentVersion={version}
          matchingBackup={matchingBackup}
          onCancel={() => setConfirmTarget(null)}
        />
      )}
    </>
  );
}
