import { AlertCircle, CheckCircle2, Download, LoaderCircle, RefreshCw } from "lucide-react";
import { NodeTriedList } from "../../features/plugin-kernel/NodeTriedList";
import { useTranslation } from "../../i18n";
import { formatNodeMirrorLabel } from "./marketInstallQueue";
import type { OnboardingRuntimeController } from "./useOnboardingRuntime";
import "./OnboardingRuntimeStrip.css";

function megabytes(bytes: number): string {
  return (bytes / 1024 / 1024).toFixed(1);
}

export function OnboardingRuntimeStrip({
  runtime,
  onOpenOffline,
}: {
  runtime: OnboardingRuntimeController;
  onOpenOffline?: () => void;
}) {
  const text = useTranslation().onboarding.runtime;
  const { node, summary, queue } = runtime;
  const showNode = node !== null && node.state !== "ready";
  const showQueue = summary.total > 0 || queue.queuedForNode;
  if (!showNode && !showQueue) return null;

  const percent =
    node?.state === "downloading" && node.total
      ? Math.min(100, Math.round((node.downloaded / node.total) * 100))
      : null;
  const mirror = node?.state === "downloading" ? formatNodeMirrorLabel(node.source) : null;

  return (
    <div
      className={[
        "onboarding-runtime",
        node?.state === "failed" ? "onboarding-runtime--failed" : "",
        summary.allDone && !showNode ? "onboarding-runtime--done" : "",
      ].filter(Boolean).join(" ")}
      role="status"
      aria-live="polite"
      data-onboarding-runtime={node?.state ?? (summary.allDone ? "done" : "queue")}
    >
      {showNode && (
        <div className="onboarding-runtime__row">
          <span className="onboarding-runtime__icon" aria-hidden="true">
            {node.state === "failed" ? (
              <AlertCircle size={14} />
            ) : node.state === "downloading" ? (
              <Download size={14} />
            ) : (
              <LoaderCircle size={14} className="onboarding-runtime__spin" />
            )}
          </span>
          <div className="onboarding-runtime__body">
            <div className="onboarding-runtime__title">
              <span>
                {node.state === "failed"
                  ? text.failed
                  : node.state === "downloading"
                    ? text.downloading
                    : text.checking}
              </span>
              {node.state === "downloading" && (
                <span className="onboarding-runtime__meta">
                  {node.total
                    ? text.size(megabytes(node.downloaded), megabytes(node.total))
                    : text.sizeUnknown(megabytes(node.downloaded))}
                </span>
              )}
            </div>
            {mirror && (
              <div className="onboarding-runtime__mirror" data-node-mirror={mirror}>
                {text.mirror(mirror)}
              </div>
            )}
            {node.state === "downloading" && (
              <div
                className="onboarding-runtime__bar"
                role="progressbar"
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={percent ?? undefined}
              >
                <span className="onboarding-runtime__fill" style={{ width: `${percent ?? 12}%` }} />
              </div>
            )}
            {node.state === "failed" && node.error && (
              <div className="onboarding-runtime__error">{node.error}</div>
            )}
            <NodeTriedList node={node} className="onboarding-runtime__mirror" />
          </div>
          {node.state === "failed" && (
            <div className="onboarding-runtime__actions">
              <button
                type="button"
                className="onboarding__chip-btn"
                data-action="onboarding-node-retry"
                onClick={runtime.retryNode}
              >
                <RefreshCw size={11} aria-hidden="true" />
                {text.retry}
              </button>
              {onOpenOffline && (
                <button
                  type="button"
                  className="onboarding__chip-btn"
                  data-action="onboarding-node-offline"
                  onClick={onOpenOffline}
                >
                  {text.openOffline}
                </button>
              )}
            </div>
          )}
        </div>
      )}
      {showQueue && (
        <div className="onboarding-runtime__queue" data-onboarding-queue-summary>
          <span className="onboarding-runtime__icon" aria-hidden="true">
            {summary.allDone ? (
              <CheckCircle2 size={13} />
            ) : summary.failed > 0 && !summary.active ? (
              <AlertCircle size={13} />
            ) : (
              <LoaderCircle size={13} className="onboarding-runtime__spin" />
            )}
          </span>
          <span className="onboarding-runtime__queue-text">
            {queue.queuedForNode
              ? text.queuedSummary(summary.waitingNode || summary.total || queue.bundleIds.length || queue.personas.length)
              : summary.allDone
                ? text.doneSummary(summary.installed)
                : summary.failed > 0 && !summary.active
                  ? text.failedSummary(summary.failed)
                  : text.installingSummary(summary.installed, summary.total)}
          </span>
        </div>
      )}
    </div>
  );
}
