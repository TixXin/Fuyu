import { hexCode, type InstallPhase, type InstallState } from "./model.ts";
import { text } from "./text.ts";
import "./install.css";

const BUSY: ReadonlySet<InstallPhase> = new Set(["checking", "everything", "es", "starting"]);

export function isInstalling(install: InstallState): boolean {
  return BUSY.has(install.phase);
}

function progressText(install: InstallState, esOnly: boolean): string {
  switch (install.phase) {
    case "checking":
      return text.installChecking;
    case "everything":
      return `${text.installStep("Everything", install.step, install.total)} ${text.installUac}`;
    case "es":
      return text.installStep("es.exe", install.step, install.total);
    case "starting":
      return text.starting;
    case "done":
      return text.installDone;
    default:
      return esOnly ? text.installEsHint : text.installHint;
  }
}

interface InstallPanelProps {
  install: InstallState;
  esOnly: boolean;
  onInstall: () => void;
}

export function InstallPanel({ install, esOnly, onInstall }: InstallPanelProps) {
  if (install.phase === "no-winget") {
    return (
      <div className="fuyu-fs-install">
        <p className="fuyu-fs-install__warn" role="status">
          {text.noWinget}
        </p>
      </div>
    );
  }
  const busy = isInstalling(install);
  const failed = install.phase === "failed";
  return (
    <div className="fuyu-fs-install">
      <div className="fuyu-fs-install__row">
        <button type="button" className="fuyu-fs-install__button" disabled={busy} onClick={onInstall}>
          {failed ? text.installRetry : text.install}
        </button>
      </div>
      {failed ? (
        <div className="fuyu-fs-install__failure" role="status">
          <p className="fuyu-fs-install__warn">{text.installFailed(text.failures[install.failure ?? "unknown"])}</p>
          {install.detail && <p className="fuyu-fs-install__muted">{install.detail}</p>}
          {install.code !== null && <p className="fuyu-fs-install__muted">{text.installCode(hexCode(install.code))}</p>}
        </div>
      ) : (
        <p className="fuyu-fs-install__status" aria-live="polite">
          {progressText(install, esOnly)}
        </p>
      )}
    </div>
  );
}
