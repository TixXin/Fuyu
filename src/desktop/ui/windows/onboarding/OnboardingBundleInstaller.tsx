import { AlertCircle, CheckCircle2, Clock, LoaderCircle, RefreshCw } from "lucide-react";
import { useLocale, useTranslation } from "../../i18n";
import { bundleText } from "../../lib/onboarding-bundle/recommend";
import type { OnboardingInstallItem } from "./marketInstallQueue";
import type { OnboardingRuntimeController } from "./useOnboardingRuntime";
import "./OnboardingBundleInstaller.css";

function phaseText(
  item: OnboardingInstallItem,
  text: ReturnType<typeof useTranslation>["onboarding"]["runtime"],
): string {
  if (item.status === "waiting-node") return text.itemWaitingNode;
  if (item.status === "queued") return text.itemQueued;
  if (item.status === "installed") return text.itemInstalled;
  if (item.status === "failed") return text.itemFailed;
  if (item.phase === "download") {
    if (item.total && item.total > 0) {
      const pct = Math.min(100, Math.round((item.received / item.total) * 100));
      return `${text.itemPhaseDownload} ${pct}%`;
    }
    return text.itemPhaseDownload;
  }
  if (item.phase === "install") return text.itemPhaseInstall;
  if (item.phase === "start") return text.itemPhaseStart;
  return text.itemInstalling;
}

export function OnboardingBundleInstaller({
  runtime,
}: {
  runtime: OnboardingRuntimeController;
}) {
  const { locale } = useLocale();
  const text = useTranslation().onboarding.runtime;
  const { queue, summary } = runtime;
  if (queue.items.length === 0 && !queue.queuedForNode) return null;

  const hostDisabled = runtime.hostInitialized && !runtime.hostEnabled;

  return (
    <div className="onboarding-installer" data-onboarding-installer>
      {queue.queuedForNode && (
        <p className="onboarding-installer__banner" role="status" data-installer-queued>
          {hostDisabled ? <AlertCircle size={13} aria-hidden="true" /> : <Clock size={13} aria-hidden="true" />}
          <span>{hostDisabled ? text.hostDisabledBanner : text.queuedBanner}</span>
        </p>
      )}
      {summary.allDone && (
        <p className="onboarding-installer__banner onboarding-installer__banner--done" role="status" data-installer-done>
          <CheckCircle2 size={13} aria-hidden="true" />
          <span>{text.allDoneBanner(summary.installed)}</span>
        </p>
      )}
      {queue.items.length > 0 && (
        <ul className="onboarding-installer__list">
          {queue.items.map((item) => (
            <li
              key={item.name}
              className={`onboarding-installer__item onboarding-installer__item--${item.status}`}
              data-install-plugin={item.name}
              data-install-status={item.status}
            >
              <span className="onboarding-installer__icon" aria-hidden="true">
                {item.status === "installed" ? (
                  <CheckCircle2 size={14} />
                ) : item.status === "failed" ? (
                  <AlertCircle size={14} />
                ) : item.status === "installing" ? (
                  <LoaderCircle size={14} className="onboarding-installer__spin" />
                ) : (
                  <Clock size={14} />
                )}
              </span>
              <div className="onboarding-installer__info">
                <div className="onboarding-installer__head">
                  <span className="onboarding-installer__name">{bundleText(item.displayName, locale)}</span>
                  <span className="onboarding-installer__state">{phaseText(item, text)}</span>
                </div>
                {item.status === "installing" && item.total && item.total > 0 && (
                  <div className="onboarding-installer__bar">
                    <span
                      className="onboarding-installer__fill"
                      style={{ width: `${Math.min(100, Math.round((item.received / item.total) * 100))}%` }}
                    />
                  </div>
                )}
                {item.status === "failed" && item.error && (
                  <p className="onboarding-installer__error" role="alert">
                    {item.error}
                  </p>
                )}
              </div>
              {item.status === "failed" && (
                <button
                  type="button"
                  className="onboarding__chip-btn"
                  data-retry-plugin={item.name}
                  onClick={() => runtime.retryPlugin(item.name)}
                >
                  <RefreshCw size={11} aria-hidden="true" />
                  {text.itemRetry}
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
