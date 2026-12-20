import { useCallback, useEffect, useState } from "react";
import { SettingsChoice } from "../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useErrorText, useTranslation } from "../../i18n";
import {
  clearMobileNewSessionLog,
  getMobileNewSessionGrant,
  listenMobileNewSessionGrantsChanged,
  pickMobileNewSessionDir,
  setMobileNewSessionGrant,
  type MobileNewSessionState,
  type NewSessionDirInput,
  type NewSessionPermissionCap,
  type SetNewSessionGrantInput,
} from "./mobile-new-session/api";
import {
  MobileNewSessionDirsSection,
  MobileNewSessionLogList,
} from "./mobile-new-session/MobileNewSessionSections";
import { AGENT_PROVIDER_LABELS } from "./status";
import "./AgentMobileNewSessionSettings.css";

function toInput(state: MobileNewSessionState): SetNewSessionGrantInput {
  return {
    enabled: state.grant.enabled,
    allowedDevices: [...state.grant.allowedDevices],
    dirs: state.grant.dirs.map((dir) => ({ id: dir.id, path: dir.path, label: dir.label })),
    agents: [...state.grant.agents],
    maxPermissionMode: state.grant.maxPermissionMode,
  };
}

export function AgentMobileNewSessionSettings() {
  const text = useTranslation().settings.agent.mobileNewSession;
  const errorText = useErrorText();
  const [state, setState] = useState<MobileNewSessionState | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmEnable, setConfirmEnable] = useState(false);
  const [confirmDisable, setConfirmDisable] = useState(false);
  const [stopOnDisable, setStopOnDisable] = useState(false);

  const reload = useCallback(async () => {
    try {
      const next = await getMobileNewSessionGrant();
      setState(next);
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
    }
  }, [errorText]);

  useEffect(() => {
    void reload();
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void listenMobileNewSessionGrantsChanged(() => {
      if (!cancelled) void reload();
    }).then((off) => {
      if (cancelled) off();
      else unlisten = off;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [reload]);

  const commit = async (patch: (prev: SetNewSessionGrantInput) => SetNewSessionGrantInput, stopRunning = false) => {
    if (!state || busy) return;
    setBusy(true);
    setError(null);
    try {
      await setMobileNewSessionGrant(patch(toInput(state)), stopRunning);
      setConfirmEnable(false);
      setConfirmDisable(false);
      await reload();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  const handleToggleMaster = (checked: boolean) => {
    if (!state) return;
    if (checked) {
      setConfirmDisable(false);
      setConfirmEnable(true);
      return;
    }
    setConfirmEnable(false);
    if (state.runningCount > 0) {
      setStopOnDisable(false);
      setConfirmDisable(true);
      return;
    }
    void commit((prev) => ({ ...prev, enabled: false }), false);
  };

  const toggleDevice = (deviceId: string) => {
    void commit((prev) => ({
      ...prev,
      allowedDevices: prev.allowedDevices.includes(deviceId)
        ? prev.allowedDevices.filter((item) => item !== deviceId)
        : [...prev.allowedDevices, deviceId],
    }));
  };

  const toggleAgent = (provider: string) => {
    void commit((prev) => ({
      ...prev,
      agents: prev.agents.includes(provider)
        ? prev.agents.filter((item) => item !== provider)
        : [...prev.agents, provider],
    }));
  };

  const removeDir = (dirId: string) => {
    void commit((prev) => ({ ...prev, dirs: prev.dirs.filter((dir) => dir.id !== dirId) }));
  };

  const addDir = (dir: NewSessionDirInput) => {
    void commit((prev) => ({ ...prev, dirs: [...prev.dirs, dir] }));
  };

  const handleBrowseDir = async () => {
    const picked = await pickMobileNewSessionDir(text.addDirTitle);
    if (picked) addDir({ path: picked });
  };

  const handleClearLogs = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await clearMobileNewSessionLog();
      await reload();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };

  const grant = state?.grant;

  return (
    <SettingsGroup
      title={text.title}
      hint={text.hint}
      footer={error ? <p className="mns-settings__alert" role="alert">{error}</p> : undefined}
    >
      <SettingsToggleRow
        title={text.enableToggle}
        description={text.enableWarning}
        checked={Boolean(grant?.enabled)}
        disabled={!state || busy}
        onChange={handleToggleMaster}
      />

      {confirmEnable ? (
        <div className="mns-settings__confirm" role="region" aria-label={text.confirmEnableTitle}>
          <p className="mns-settings__confirm-title">{text.confirmEnableTitle}</p>
          <p className="mns-settings__confirm-body">{text.confirmEnableBody}</p>
          <div className="mns-settings__confirm-actions">
            <button
              className="mns-settings__btn mns-settings__btn--primary"
              type="button"
              disabled={busy}
              onClick={() => void commit((prev) => ({ ...prev, enabled: true }))}
            >
              {text.confirmEnableAction}
            </button>
            <button className="mns-settings__btn mns-settings__btn--ghost" type="button" disabled={busy} onClick={() => setConfirmEnable(false)}>
              {text.cancel}
            </button>
          </div>
        </div>
      ) : null}

      {confirmDisable && state ? (
        <div className="mns-settings__confirm" role="region" aria-label={text.confirmDisableTitle}>
          <p className="mns-settings__confirm-title">{text.confirmDisableTitle}</p>
          <label className="mns-settings__check">
            <input type="checkbox" checked={stopOnDisable} onChange={(event) => setStopOnDisable(event.target.checked)} />
            <span>{text.confirmDisableStopRunning(state.runningCount)}</span>
          </label>
          <div className="mns-settings__confirm-actions">
            <button
              className="mns-settings__btn mns-settings__btn--primary"
              type="button"
              disabled={busy}
              onClick={() => void commit((prev) => ({ ...prev, enabled: false }), stopOnDisable)}
            >
              {text.confirmDisableAction}
            </button>
            <button className="mns-settings__btn mns-settings__btn--ghost" type="button" disabled={busy} onClick={() => setConfirmDisable(false)}>
              {text.cancel}
            </button>
          </div>
        </div>
      ) : null}

      {state && grant ? (
        <>
          <SettingsRow
            title={text.permissionCapTitle}
            hint={text.permissionCapHint}
            description={grant.maxPermissionMode === "acceptEdits" ? text.permissionCapAcceptEditsWarn : undefined}
            control={
              <SettingsChoice<NewSessionPermissionCap>
                value={grant.maxPermissionMode}
                ariaLabel={text.permissionCapTitle}
                options={[
                  { value: "default", label: text.permissionCapOptions.default },
                  { value: "acceptEdits", label: text.permissionCapOptions.acceptEdits },
                ]}
                onChange={(maxPermissionMode) => void commit((prev) => ({ ...prev, maxPermissionMode }))}
              />
            }
          />

          <div className="mns-settings__section">
            <div className="mns-settings__head">
              <span className="mns-settings__label">{text.devicesTitle}</span>
            </div>
            {state.pairedDevices.length === 0 ? (
              <p className="mns-settings__empty">{text.devicesEmpty}</p>
            ) : (
              <ul className="mns-settings__list">
                {state.pairedDevices.map((device) => (
                  <li key={device.id} className="mns-settings__item">
                    <label className="mns-settings__check">
                      <input
                        type="checkbox"
                        checked={grant.allowedDevices.includes(device.id)}
                        disabled={busy}
                        onChange={() => toggleDevice(device.id)}
                      />
                      <span className="mns-settings__item-name">{device.name}</span>
                    </label>
                  </li>
                ))}
              </ul>
            )}
          </div>

          <div className="mns-settings__section">
            <div className="mns-settings__head">
              <span className="mns-settings__label">{text.agentsTitle}</span>
            </div>
            <ul className="mns-settings__list">
              {state.installedAgents.map((agent) => {
                const checked = grant.agents.includes(agent.provider);
                const label = (AGENT_PROVIDER_LABELS as Record<string, string>)[agent.provider] ?? agent.provider;
                return (
                  <li key={agent.provider} className="mns-settings__item">
                    <label className="mns-settings__check">
                      <input
                        type="checkbox"
                        checked={checked}
                        disabled={busy || (!checked && !agent.installed)}
                        onChange={() => toggleAgent(agent.provider)}
                      />
                      <span className="mns-settings__item-name">{label}</span>
                    </label>
                    <span className={`mns-settings__badge ${agent.installed ? "mns-settings__badge--ok" : "mns-settings__badge--warn"}`}>
                      {agent.installed ? text.agentInstalled : text.agentNotInstalled}
                    </span>
                  </li>
                );
              })}
            </ul>
          </div>

          <MobileNewSessionDirsSection
            dirs={grant.dirs}
            recentDirs={state.recentDirs}
            busy={busy}
            onBrowse={() => void handleBrowseDir()}
            onAdd={addDir}
            onRemove={removeDir}
          />
          <MobileNewSessionLogList logs={state.logs} busy={busy} onClear={() => void handleClearLogs()} />
        </>
      ) : null}
    </SettingsGroup>
  );
}
