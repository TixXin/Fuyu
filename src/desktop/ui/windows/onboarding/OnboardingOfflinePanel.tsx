import { useEffect, useState } from "react";
import { Check, Copy, FileArchive, FolderOpen, Sparkles } from "lucide-react";
import {
  getPluginHostNodeArchive,
  importPluginHostNode,
  pickNodeArchiveFile,
  type HostNodeArchiveGuide,
} from "../../features/plugin-kernel/api";
import { useErrorText, useTranslation } from "../../i18n";
import { OnboardingOfflineFuyuCard } from "./OnboardingOfflineFuyuCard";
import type { OnboardingRuntimeController } from "./useOnboardingRuntime";
import "./OnboardingOfflinePanel.css";

export function OnboardingOfflinePanel({
  runtime,
  onStartEmptyIsland,
}: {
  runtime: OnboardingRuntimeController;
  onStartEmptyIsland: () => void;
}) {
  const text = useTranslation().onboarding.origin.offline;
  const errorText = useErrorText();
  const [archive, setArchive] = useState<HostNodeArchiveGuide | null>(null);
  const [showGuide, setShowGuide] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [importingNode, setImportingNode] = useState(false);
  const [nodeImported, setNodeImported] = useState(false);
  const [nodeError, setNodeError] = useState<string | null>(null);

  useEffect(() => {
    if (!showGuide || archive) return;
    let cancelled = false;
    void getPluginHostNodeArchive()
      .then((guide) => {
        if (!cancelled) setArchive(guide);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [archive, showGuide]);

  const copyText = (key: string, value: string) => {
    void navigator.clipboard
      ?.writeText(value)
      .then(() => setCopiedKey(key))
      .catch(() => undefined);
  };

  const handleImportNode = async () => {
    if (importingNode) return;
    setNodeError(null);
    setNodeImported(false);
    try {
      const path = await pickNodeArchiveFile(text.importNodeAction);
      if (!path) return;
      setImportingNode(true);
      await importPluginHostNode(path);
      setNodeImported(true);
      runtime.markNodeChecking();
    } catch (error: unknown) {
      setNodeError(errorText(error));
    } finally {
      setImportingNode(false);
    }
  };

  return (
    <div className="onboarding-offline" data-onboarding-offline>
      <div className="onboarding-offline__head">
        <span className="onboarding-offline__title">{text.title}</span>
        <span className="onboarding-offline__hint">{text.hint}</span>
      </div>

      <div className="onboarding-offline__cards">
        <div className="onboarding-offline__card" data-offline-exit="node">
          <div className="onboarding-offline__card-head">
            <FileArchive size={15} aria-hidden="true" />
            <span>{text.importNodeTitle}</span>
          </div>
          <p className="onboarding-offline__desc">{text.importNodeDesc}</p>
          <div className="onboarding-offline__actions">
            <button
              type="button"
              className="onboarding__button"
              data-action="onboarding-import-node"
              disabled={importingNode}
              onClick={() => void handleImportNode()}
            >
              <FolderOpen size={13} aria-hidden="true" />
              {importingNode ? text.importingNode : text.importNodeAction}
            </button>
            <button
              type="button"
              className="onboarding__button onboarding__button--quiet"
              data-action="onboarding-node-guide-toggle"
              aria-expanded={showGuide}
              onClick={() => setShowGuide((open) => !open)}
            >
              {text.importNodeGuideToggle}
            </button>
          </div>
          {nodeImported && <p className="onboarding-offline__ok" role="status">{text.importNodeDone}</p>}
          {nodeError && <p className="onboarding-offline__error" role="alert">{nodeError}</p>}
          {showGuide && archive && (
            <dl className="onboarding-offline__guide" data-onboarding-node-guide>
              <div className="onboarding-offline__guide-row">
                <dt>{text.importNodeFile}</dt>
                <dd>
                  <code>{archive.fileName}</code>
                  <button type="button" className="onboarding__chip-btn" onClick={() => copyText("file", archive.fileName)}>
                    {copiedKey === "file" ? <Check size={11} aria-hidden="true" /> : <Copy size={11} aria-hidden="true" />}
                    {copiedKey === "file" ? text.copied : text.copy}
                  </button>
                </dd>
              </div>
              <div className="onboarding-offline__guide-row">
                <dt>{text.importNodeSha256}</dt>
                <dd>
                  <code>{archive.sha256}</code>
                  <button type="button" className="onboarding__chip-btn" onClick={() => copyText("sha", archive.sha256)}>
                    {copiedKey === "sha" ? <Check size={11} aria-hidden="true" /> : <Copy size={11} aria-hidden="true" />}
                    {copiedKey === "sha" ? text.copied : text.copy}
                  </button>
                </dd>
              </div>
            </dl>
          )}
        </div>

        <OnboardingOfflineFuyuCard runtime={runtime} onStartEmptyIsland={onStartEmptyIsland} />

        <div className="onboarding-offline__card" data-offline-exit="empty-island">
          <div className="onboarding-offline__card-head">
            <Sparkles size={15} aria-hidden="true" />
            <span>{text.emptyIslandAction}</span>
          </div>
          <p className="onboarding-offline__desc">{text.emptyIslandDesc}</p>
          <div className="onboarding-offline__actions">
            <button
              type="button"
              className="onboarding__button onboarding__button--primary"
              data-action="onboarding-start-empty-island"
              onClick={onStartEmptyIsland}
            >
              {text.emptyIslandAction}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
