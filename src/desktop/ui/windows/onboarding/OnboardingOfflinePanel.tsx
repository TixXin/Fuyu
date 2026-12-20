import { useEffect, useState } from "react";
import { Check, Copy, FileArchive, FolderOpen, PackagePlus, Sparkles } from "lucide-react";
import {
  marketV1,
  type MarketBatchInstallResult,
  type MarketInspectedPackageBatch,
} from "@fuyu/plugin-services";
import {
  getPluginHostNodeArchive,
  importPluginHostNode,
  pickNodeArchiveFile,
  pickPluginPackageFiles,
  readPluginPackageFiles,
  type HostNodeArchiveGuide,
  type PendingPluginPackage,
} from "../../features/plugin-kernel/api";
import { windowServices } from "../../features/plugin-kernel/services";
import { useErrorText, useTranslation } from "../../i18n";
import type { OnboardingRuntimeController } from "./useOnboardingRuntime";
import "./OnboardingOfflinePanel.css";

const market = windowServices.get(marketV1);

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
  const [manualBusy, setManualBusy] = useState(false);
  const [manualError, setManualError] = useState<string | null>(null);
  const [fuyuBusy, setFuyuBusy] = useState(false);
  const [fuyuError, setFuyuError] = useState<string | null>(null);
  const [pickedFiles, setPickedFiles] = useState<PendingPluginPackage[]>([]);
  const [inspected, setInspected] = useState<MarketInspectedPackageBatch | null>(null);
  const [installResult, setInstallResult] = useState<MarketBatchInstallResult | null>(null);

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

  const handleToggleManual = async (next: boolean) => {
    if (manualBusy) return;
    setManualError(null);
    setManualBusy(true);
    try {
      await runtime.setManualAllowed(next);
    } catch (error: unknown) {
      setManualError(errorText(error));
    } finally {
      setManualBusy(false);
    }
  };

  const handlePickFuyu = async () => {
    if (fuyuBusy || !runtime.hostConnected || !runtime.manualAllowed) return;
    setFuyuError(null);
    setInstallResult(null);
    try {
      const paths = await pickPluginPackageFiles(text.importFuyuPick);
      if (paths.length === 0) return;
      setFuyuBusy(true);
      const loaded = await readPluginPackageFiles(paths);
      if (loaded.length === 0) return;
      const batch = await market.inspectPackages({ files: loaded });
      setPickedFiles(loaded);
      setInspected(batch);
    } catch (error: unknown) {
      setFuyuError(errorText(error));
    } finally {
      setFuyuBusy(false);
    }
  };

  const handleConfirmFuyu = async () => {
    if (fuyuBusy || !runtime.manualAllowed || pickedFiles.length === 0) return;
    setFuyuError(null);
    setFuyuBusy(true);
    try {
      const result = await market.installFiles({ files: pickedFiles, allowPartial: true });
      setInstallResult(result);
      setPickedFiles([]);
      setInspected(null);
    } catch (error: unknown) {
      setFuyuError(errorText(error));
    } finally {
      setFuyuBusy(false);
    }
  };

  const installableCount = inspected
    ? inspected.items.filter((item) => item.ok && !item.signature.blocked).length
    : 0;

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

        <div className="onboarding-offline__card" data-offline-exit="fuyu">
          <div className="onboarding-offline__card-head">
            <PackagePlus size={15} aria-hidden="true" />
            <span>{text.importFuyuTitle}</span>
          </div>
          <p className="onboarding-offline__desc">{text.importFuyuDesc}</p>
          {!runtime.hostConnected ? (
            <p className="onboarding-offline__note" data-fuyu-needs-node>{text.importFuyuNeedsNode}</p>
          ) : (
            <>
              <label className="onboarding-offline__toggle">
                <input
                  type="checkbox"
                  data-action="onboarding-manual-toggle"
                  checked={runtime.manualAllowed}
                  disabled={manualBusy}
                  onChange={(event) => void handleToggleManual(event.target.checked)}
                />
                <span className="onboarding-offline__toggle-text">
                  <span>{text.manualToggleLabel}</span>
                  <span className="onboarding-offline__toggle-hint">{text.manualToggleHint}</span>
                </span>
              </label>
              {manualError && <p className="onboarding-offline__error" role="alert">{manualError}</p>}
              <div className="onboarding-offline__actions">
                <button
                  type="button"
                  className="onboarding__button"
                  data-action="onboarding-pick-fuyu"
                  disabled={!runtime.manualAllowed || fuyuBusy}
                  onClick={() => void handlePickFuyu()}
                >
                  {fuyuBusy ? text.importFuyuInspecting : text.importFuyuPick}
                </button>
                {inspected && installableCount > 0 && (
                  <button
                    type="button"
                    className="onboarding__button onboarding__button--primary"
                    data-action="onboarding-confirm-fuyu"
                    disabled={!runtime.manualAllowed || fuyuBusy}
                    onClick={() => void handleConfirmFuyu()}
                  >
                    {fuyuBusy ? text.importFuyuInstalling : text.importFuyuConfirm(installableCount)}
                  </button>
                )}
              </div>
              {inspected && (
                <ul className="onboarding-offline__batch" data-onboarding-fuyu-batch>
                  {inspected.items.map((item) => (
                    <li key={`${item.index}:${item.fileName}`} className="onboarding-offline__batch-item">
                      <span>{item.ok ? `${item.id}@${item.version}` : item.fileName}</span>
                      {!item.ok ? (
                        <span className="onboarding-offline__error">{item.message}</span>
                      ) : item.signature.blocked ? (
                        <span className="onboarding-offline__error">{text.importFuyuBlocked}</span>
                      ) : item.missingDependencies.length > 0 ? (
                        <span className="onboarding-offline__error">
                          {text.importFuyuMissingDeps(item.missingDependencies.map((dep) => dep.name).join(", "))}
                        </span>
                      ) : null}
                    </li>
                  ))}
                </ul>
              )}
              {installResult && (
                <p className="onboarding-offline__ok" role="status" data-onboarding-fuyu-done>
                  {text.importFuyuDone(installResult.installed.length, installResult.failed.length)}
                </p>
              )}
              {fuyuError && <p className="onboarding-offline__error" role="alert">{fuyuError}</p>}
            </>
          )}
        </div>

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
