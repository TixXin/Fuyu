import { useMemo, useState } from "react";
import { PackagePlus, RefreshCw } from "lucide-react";
import {
  marketV1,
  type MarketBatchInstallResult,
  type MarketInspectedPackageBatch,
} from "@fuyu/plugin-services";
import {
  pickPluginPackageFiles,
  readPluginPackageFiles,
  type PendingPluginPackage,
} from "../../features/plugin-kernel/api";
import { windowServices } from "../../features/plugin-kernel/services";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import {
  summarizeBatchInstallResult,
  summarizeOfflineBatch,
  type OfflineBatchSkipDetail,
} from "./offlineBatchSummary";
import type { OnboardingRuntimeController } from "./useOnboardingRuntime";

const market = windowServices.get(marketV1);

export function OnboardingOfflineFuyuCard({
  runtime,
  onStartEmptyIsland,
}: {
  runtime: OnboardingRuntimeController;
  onStartEmptyIsland: () => void;
}) {
  const { locale } = useLocale();
  const text = useTranslation().onboarding.origin.offline;
  const errorText = useErrorText();
  const [manualBusy, setManualBusy] = useState(false);
  const [manualError, setManualError] = useState<string | null>(null);
  const [fuyuBusy, setFuyuBusy] = useState(false);
  const [fuyuError, setFuyuError] = useState<string | null>(null);
  const [pickedFiles, setPickedFiles] = useState<PendingPluginPackage[]>([]);
  const [inspected, setInspected] = useState<MarketInspectedPackageBatch | null>(null);
  const [installResult, setInstallResult] = useState<MarketBatchInstallResult | null>(null);

  const joinNames = (names: readonly string[]) => names.join(locale === "en" ? ", " : "、");

  const describeSkip = (skip: OfflineBatchSkipDetail): string => {
    switch (skip.kind) {
      case "revoked": {
        const first = skip.reasons?.[0];
        const reason = first ? (locale === "en" ? first.en : first["zh-CN"]) : "";
        return reason ? text.importFuyuRevokedWithReason(reason) : text.importFuyuRevoked;
      }
      case "official-no-index":
        return text.importFuyuOfficialNoIndex;
      case "official-revocations-missing":
        return text.importFuyuOfficialRevocationsMissing;
      case "official-revocations-stale":
        return text.importFuyuOfficialRevocationsStale;
      case "official-blocked":
        return text.importFuyuBlocked;
      case "missing-deps":
        return skip.dependencies.length > 0 ? text.importFuyuMissingDeps(joinNames(skip.dependencies)) : skip.message;
      case "excluded-deps":
        return skip.dependencies.length > 0 ? text.importFuyuExcludedDeps(joinNames(skip.dependencies)) : skip.message;
      case "duplicate":
        return text.importFuyuDuplicate;
      case "circular":
        return text.importFuyuCircular;
      default:
        return skip.message;
    }
  };

  const batchSummary = useMemo(() => (inspected ? summarizeOfflineBatch(inspected) : null), [inspected]);
  const resultSummary = useMemo(() => (installResult ? summarizeBatchInstallResult(installResult) : null), [installResult]);
  const installableCount = batchSummary?.installable.length ?? 0;
  const showOfficialOfflineExit = Boolean(
    batchSummary?.hasOfficialNoIndex
    || batchSummary?.hasOfficialRevocationIssue
    || resultSummary?.hasOfficialNoIndex
    || resultSummary?.hasOfficialRevocationIssue,
  );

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
    if (fuyuBusy || !runtime.manualAllowed || pickedFiles.length === 0 || installableCount === 0) return;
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

  const handleRefreshMarket = async () => {
    if (fuyuBusy || !runtime.hostConnected) return;
    setFuyuError(null);
    setFuyuBusy(true);
    try {
      await market.refresh();
      if (pickedFiles.length > 0) setInspected(await market.inspectPackages({ files: pickedFiles }));
    } catch (error: unknown) {
      setFuyuError(errorText(error));
    } finally {
      setFuyuBusy(false);
    }
  };

  return (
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
            {batchSummary && installableCount > 0 && (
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
          {batchSummary && batchSummary.installable.length > 0 && (
            <div className="onboarding-offline__batch-group" data-onboarding-fuyu-installable>
              <span className="onboarding-offline__batch-label">
                {text.importFuyuWillInstallTitle(batchSummary.installable.length)}
              </span>
              <ul className="onboarding-offline__batch" data-onboarding-fuyu-batch>
                {batchSummary.installable.map((item) => (
                  <li key={`${item.index}:${item.fileName}`} className="onboarding-offline__batch-item">
                    <span>{item.label}</span>
                    {item.signerChanged && <span className="onboarding-offline__error" data-fuyu-signer-changed>{text.importFuyuSignerChanged}</span>}
                  </li>
                ))}
              </ul>
            </div>
          )}
          {batchSummary && batchSummary.skipped.length > 0 && (
            <div className="onboarding-offline__batch-group" data-onboarding-fuyu-skipped>
              <span className="onboarding-offline__batch-label onboarding-offline__batch-label--warn">
                {text.importFuyuSkippedTitle(batchSummary.skipped.length)}
              </span>
              <ul className="onboarding-offline__batch">
                {batchSummary.skipped.map((item) => (
                  <li
                    key={`${item.index}:${item.fileName}`}
                    className="onboarding-offline__batch-item onboarding-offline__batch-item--skipped"
                    data-fuyu-skip-kind={item.skip?.kind}
                  >
                    <span className="onboarding-offline__batch-name">{item.label}</span>
                    {item.skip && <span className="onboarding-offline__error">{describeSkip(item.skip)}</span>}
                  </li>
                ))}
              </ul>
            </div>
          )}
          {resultSummary && (
            <div className="onboarding-offline__result" data-onboarding-fuyu-result>
              <p
                className={resultSummary.installedCount > 0 ? "onboarding-offline__ok" : "onboarding-offline__error"}
                role={resultSummary.installedCount > 0 ? "status" : "alert"}
                data-onboarding-fuyu-done
              >
                {resultSummary.failedCount > 0
                  ? text.importFuyuDoneWithFailed(
                    resultSummary.installedCount,
                    resultSummary.failedCount,
                    joinNames(resultSummary.failedLabels),
                  )
                  : text.importFuyuDone(resultSummary.installedCount, 0)}
              </p>
              {resultSummary.failedItems.length > 0 && (
                <ul className="onboarding-offline__batch" data-onboarding-fuyu-failed-list>
                  {resultSummary.failedItems.map((item) => (
                    <li
                      key={`${item.index}:${item.fileName}`}
                      className="onboarding-offline__batch-item onboarding-offline__batch-item--skipped"
                      data-fuyu-failed-id={item.label}
                    >
                      <span className="onboarding-offline__batch-name">{item.label}</span>
                      <span className="onboarding-offline__error">{describeSkip(item.skip)}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
          {showOfficialOfflineExit && (
            <div className="onboarding-offline__official-exit" data-onboarding-official-offline-exit>
              <p className="onboarding-offline__note">{text.importFuyuOfficialNoIndexHint}</p>
              <div className="onboarding-offline__actions">
                <button
                  type="button"
                  className="onboarding__button onboarding__button--primary"
                  data-action="onboarding-official-exit-empty-island"
                  onClick={onStartEmptyIsland}
                >
                  {text.emptyIslandAction}
                </button>
                <button
                  type="button"
                  className="onboarding__button onboarding__button--quiet"
                  data-action="onboarding-official-exit-refresh"
                  disabled={fuyuBusy || runtime.catalogLoading}
                  onClick={() => void handleRefreshMarket()}
                >
                  <RefreshCw size={12} aria-hidden="true" />
                  {text.importFuyuRefreshMarket}
                </button>
              </div>
            </div>
          )}
          {fuyuError && <p className="onboarding-offline__error" role="alert">{fuyuError}</p>}
        </>
      )}
    </div>
  );
}
