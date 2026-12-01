import { useEffect, useRef, useState } from "react";
import { InstallPanel } from "./install.tsx";
import { WINGET_ES, WINGET_EVERYTHING, type InstallState, type SearchResult } from "./model.ts";
import { text } from "./text.ts";

interface NoticeProps {
  result: SearchResult;
  install: InstallState;
  onInstall: () => void;
  onStart: () => Promise<boolean>;
  onDownload: () => void;
  onRetry: () => void;
}

function CommandLine({ command }: { command: string }) {
  const [copied, setCopied] = useState(false);
  const copy = () => {
    try {
      void navigator.clipboard.writeText(command).then(
        () => setCopied(true),
        () => setCopied(false),
      );
    } catch {
      setCopied(false);
    }
  };
  return (
    <div className="fuyu-file-search__command">
      <code>{command}</code>
      <button type="button" className="fuyu-file-search__chip" onClick={copy}>
        {copied ? text.copied : text.copy}
      </button>
    </div>
  );
}

function ManualCommands({ install, commands }: { install: InstallState; commands: readonly string[] }) {
  if (install.phase !== "failed") return null;
  return (
    <>
      <p>{text.installManual}</p>
      {commands.map((command) => (
        <CommandLine key={command} command={command} />
      ))}
    </>
  );
}

export function Notice({ result, install, onInstall, onStart, onDownload, onRetry }: NoticeProps) {
  const [starting, setStarting] = useState(false);
  const seenInstall = useRef(install.at);

  useEffect(() => {
    if (install.phase !== "done" || install.at === seenInstall.current) return;
    seenInstall.current = install.at;
    onRetry();
  }, [install.phase, install.at, onRetry]);

  if (result.status === "no-everything") {
    return (
      <div className="fuyu-file-search__notice">
        <p className="fuyu-file-search__notice-title">{text.noEverything}</p>
        <InstallPanel install={install} esOnly={false} onInstall={onInstall} />
        <ManualCommands install={install} commands={[WINGET_EVERYTHING, WINGET_ES]} />
        <p className="fuyu-file-search__muted">{text.lite}</p>
        <div className="fuyu-file-search__actions">
          <button type="button" className="fuyu-file-search__button" onClick={onDownload}>
            {text.download}
          </button>
          <button type="button" className="fuyu-file-search__button" onClick={onRetry}>
            {text.retry}
          </button>
        </div>
      </div>
    );
  }

  if (result.status === "no-es") {
    return (
      <div className="fuyu-file-search__notice">
        <p className="fuyu-file-search__notice-title">{text.noEs}</p>
        <InstallPanel install={install} esOnly onInstall={onInstall} />
        <ManualCommands install={install} commands={[WINGET_ES]} />
        <div className="fuyu-file-search__actions">
          <button type="button" className="fuyu-file-search__button" onClick={onDownload}>
            {text.download}
          </button>
          <button type="button" className="fuyu-file-search__button" onClick={onRetry}>
            {text.retry}
          </button>
        </div>
      </div>
    );
  }

  if (result.status === "not-running") {
    const start = async () => {
      setStarting(true);
      const ok = await onStart();
      setStarting(false);
      if (ok) onRetry();
    };
    return (
      <div className="fuyu-file-search__notice">
        <p className="fuyu-file-search__notice-title">{text.notRunning}</p>
        <div className="fuyu-file-search__actions">
          {result.canStart && (
            <button type="button" className="fuyu-file-search__button fuyu-file-search__button--primary" disabled={starting} onClick={() => void start()}>
              {starting ? text.starting : text.startEverything}
            </button>
          )}
          <button type="button" className="fuyu-file-search__button" onClick={onRetry}>
            {text.retry}
          </button>
        </div>
      </div>
    );
  }

  if (result.status === "unsupported") {
    return <p className="fuyu-file-search__empty">{text.unsupported}</p>;
  }

  const detail = result.message === "timeout" ? text.timeout : result.message;
  return (
    <div className="fuyu-file-search__notice">
      <p className="fuyu-file-search__notice-title">{text.failed}</p>
      {detail && <p className="fuyu-file-search__muted">{detail}</p>}
      <div className="fuyu-file-search__actions">
        <button type="button" className="fuyu-file-search__button" onClick={onRetry}>
          {text.retry}
        </button>
      </div>
    </div>
  );
}
