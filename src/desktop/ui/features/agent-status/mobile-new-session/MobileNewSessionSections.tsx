import { FolderPlus, Trash2 } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { AGENT_PROVIDER_LABELS } from "../status";
import type {
  AllowedNewSessionDir,
  NewSessionDirInput,
  NewSessionLogEntry,
  RecentDirCandidate,
} from "./api";

function formatClock(at: number): string {
  const date = new Date(at);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getMonth() + 1}/${date.getDate()} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function MobileNewSessionDirsSection({
  dirs,
  recentDirs,
  busy,
  onBrowse,
  onAdd,
  onRemove,
}: {
  dirs: AllowedNewSessionDir[];
  recentDirs: RecentDirCandidate[];
  busy: boolean;
  onBrowse: () => void;
  onAdd: (dir: NewSessionDirInput) => void;
  onRemove: (dirId: string) => void;
}) {
  const text = useTranslation().settings.agent.mobileNewSession;
  const allowedPaths = new Set(dirs.map((dir) => dir.path.toLowerCase()));
  const recentUnused = recentDirs.filter((cand) => !allowedPaths.has(cand.path.toLowerCase()));

  return (
    <div className="mns-settings__section">
      <div className="mns-settings__head">
        <span className="mns-settings__label">{text.dirsTitle(dirs.length)}</span>
        <button className="mns-settings__btn" type="button" disabled={busy || dirs.length >= 20} onClick={onBrowse}>
          <FolderPlus size={12} strokeWidth={2.2} aria-hidden="true" />
          {text.addDirButton}
        </button>
      </div>
      <p className="mns-settings__sub">{text.dirsTrustNote}</p>
      {dirs.length === 0 ? (
        <p className="mns-settings__empty">{text.dirsEmpty}</p>
      ) : (
        <ul className="mns-settings__list">
          {dirs.map((dir) => (
            <li key={dir.id} className="mns-settings__item">
              <div className="mns-settings__dir-info">
                <span className="mns-settings__item-name">{dir.label}</span>
                <code className="mns-settings__path">{dir.path}</code>
              </div>
              <button
                className="mns-settings__btn mns-settings__btn--ghost"
                type="button"
                disabled={busy}
                aria-label={text.removeDirAria(dir.label)}
                onClick={() => onRemove(dir.id)}
              >
                {text.removeDir}
              </button>
            </li>
          ))}
        </ul>
      )}
      {recentUnused.length > 0 ? (
        <div className="mns-settings__recent">
          <span className="mns-settings__sub">{text.recentDirsTitle}</span>
          <ul className="mns-settings__list">
            {recentUnused.slice(0, 8).map((cand) => {
              const canAdd = !cand.forbiddenReason && cand.claudeTrusted && dirs.length < 20;
              return (
                <li key={cand.path} className="mns-settings__item">
                  <div className="mns-settings__dir-info">
                    <span className="mns-settings__item-name">{cand.label}</span>
                    <code className="mns-settings__path">{cand.path}</code>
                    {cand.forbiddenReason ? (
                      <span className="mns-settings__warn">{text.dirForbidden}</span>
                    ) : !cand.claudeTrusted ? (
                      <span className="mns-settings__warn">{text.dirUntrusted}</span>
                    ) : null}
                  </div>
                  <button
                    className="mns-settings__btn"
                    type="button"
                    disabled={busy || !canAdd}
                    onClick={() => onAdd({ path: cand.path, label: cand.label })}
                  >
                    {text.allowDir}
                  </button>
                </li>
              );
            })}
          </ul>
        </div>
      ) : null}
    </div>
  );
}

export function MobileNewSessionLogList({
  logs,
  busy,
  onClear,
}: {
  logs: NewSessionLogEntry[];
  busy: boolean;
  onClear: () => void;
}) {
  const text = useTranslation().settings.agent.mobileNewSession;
  return (
    <div className="mns-settings__section">
      <div className="mns-settings__head">
        <span className="mns-settings__label">{text.logsTitle}</span>
        {logs.length > 0 ? (
          <button className="mns-settings__btn mns-settings__btn--ghost" type="button" disabled={busy} onClick={onClear}>
            <Trash2 size={12} strokeWidth={2.2} aria-hidden="true" />
            {text.clearLogs}
          </button>
        ) : null}
      </div>
      {logs.length === 0 ? (
        <p className="mns-settings__empty">{text.logsEmpty}</p>
      ) : (
        <ul className="mns-settings__list">
          {logs.map((entry, index) => {
            const agentName = (AGENT_PROVIDER_LABELS as Record<string, string>)[entry.provider] ?? entry.provider;
            const status = entry.accepted
              ? entry.pending
                ? text.logPending
                : text.logStarted
              : text.logDenied(entry.errorCode ?? "FAILED");
            return (
              <li key={`${entry.at}-${index}`} className="mns-settings__log-row">
                <div className="mns-settings__log-main">
                  <span className="mns-settings__log-title">
                    {entry.pairedName} · {entry.dirLabel || entry.dirId || "—"} · {agentName}
                  </span>
                  <span className="mns-settings__log-meta">
                    {entry.permissionMode} · {status}
                  </span>
                </div>
                <span className="mns-settings__time">{formatClock(entry.at)}</span>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
