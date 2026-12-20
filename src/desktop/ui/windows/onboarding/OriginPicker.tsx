import { useMemo, useState } from "react";
import { Check, ExternalLink, FileUp, FolderSync, HardDriveDownload, Layers, RefreshCw, SkipForward, type LucideIcon } from "lucide-react";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { openProfileFile, pickProfileFile } from "../../lib/profile/api.ts";
import { bundleText, type RecommendedBundle } from "../../lib/onboarding-bundle/recommend";
import type { MarketFocusTarget, SettingsFocusSection } from "../settings/storage";
import { bundlesForPersonas } from "./marketInstallQueue";
import { OnboardingBundleInstaller } from "./OnboardingBundleInstaller";
import { OnboardingOfflinePanel } from "./OnboardingOfflinePanel";
import type { Persona } from "./personas";
import type { OnboardingRuntimeController } from "./useOnboardingRuntime";
import "./OriginPicker.css";

type Origin = "sync" | "profile" | "bundles" | "offline" | "skip";

export function OriginPicker({
  bundles,
  personas = [],
  runtime,
  forceOffline = false,
  onStartEmptyIsland,
  onLeaveForSettings,
}: {
  bundles: readonly RecommendedBundle[];
  personas?: readonly Persona[];
  runtime: OnboardingRuntimeController;
  forceOffline?: boolean;
  onStartEmptyIsland: () => void;
  onLeaveForSettings: (section?: SettingsFocusSection, market?: MarketFocusTarget) => void;
}) {
  const t = useTranslation();
  const text = t.onboarding.origin;
  const { locale } = useLocale();
  const [origin, setOrigin] = useState<Origin | null>(null);
  const [picked, setPicked] = useState<readonly string[] | null>(null);
  const [profileError, setProfileError] = useState<string | null>(null);
  const errorText = useErrorText();

  const personaDefaults = useMemo(() => bundlesForPersonas(personas, bundles), [bundles, personas]);
  const chosen = useMemo(() => {
    const source = picked ?? personaDefaults;
    return source.filter((id) => bundles.some((bundle) => bundle.id === id));
  }, [bundles, personaDefaults, picked]);

  const hasFreshChosen = useMemo(() => {
    if (chosen.length === 0) return false;
    const pluginsByName = new Map((runtime.catalog?.plugins ?? []).map((plugin) => [plugin.name, plugin]));
    return bundles
      .filter((bundle) => chosen.includes(bundle.id))
      .some((bundle) => bundle.members.some((member) => pluginsByName.get(member.name)?.install?.fresh === true));
  }, [bundles, chosen, runtime.catalog?.plugins]);

  const effectiveOrigin: Origin | null = origin ?? (forceOffline || runtime.offlineNeeded ? "offline" : null);

  const options: { id: Origin; icon: LucideIcon; label: string; desc: string }[] = [
    { id: "sync", icon: FolderSync, ...text.sync },
    { id: "profile", icon: FileUp, ...text.profile },
    ...(bundles.length > 0 || runtime.hostEnabled || runtime.queue.items.length > 0
      ? [{ id: "bundles" as const, icon: Layers, ...text.bundles }]
      : []),
    { id: "offline", icon: HardDriveDownload, label: text.offline.label, desc: text.offline.desc },
    { id: "skip", icon: SkipForward, ...text.skip },
  ];

  const importProfile = () => {
    setProfileError(null);
    void pickProfileFile(text.profile.pickTitle)
      .then(async (path) => {
        if (!path) return;
        await openProfileFile(path);
        onLeaveForSettings("general");
      })
      .catch((error: unknown) => setProfileError(errorText(error)));
  };

  const toggle = (id: string) => {
    setPicked((current) => {
      const base = current ?? personaDefaults;
      return base.includes(id) ? base.filter((other) => other !== id) : [...base, id];
    });
  };

  const installInGuide = () => {
    if (chosen.length === 0) return;
    runtime.queueBundles(chosen, personas, bundles);
  };

  return (
    <section className="release-act__section origin-picker" aria-label={text.title} data-origin={effectiveOrigin ?? "none"}>
      <div className="release-act__section-head">
        <h2 className="release-act__section-title">{text.title}</h2>
        <span className="release-act__section-hint">{text.hint}</span>
      </div>
      <div className="origin-picker__options">
        {options.map(({ id, icon: Icon, label, desc }) => (
          <button key={id} type="button" className="release-act__card origin-picker__option" aria-pressed={effectiveOrigin === id} data-origin-option={id} onClick={() => setOrigin(id)}>
            <span className="release-act__card-icon" aria-hidden="true">
              <Icon size={16} />
            </span>
            <span className="release-act__card-body">
              <span className="release-act__card-title">{label}</span>
              <span className="release-act__card-desc">{desc}</span>
            </span>
          </button>
        ))}
      </div>
      {effectiveOrigin === "sync" && (
        <div className="origin-picker__panel">
          <button type="button" className="onboarding__button" data-action="onboarding-sync-open" onClick={() => onLeaveForSettings("sync")}>
            {text.sync.action}
          </button>
        </div>
      )}
      {effectiveOrigin === "profile" && (
        <div className="origin-picker__panel">
          <span className="release-act__card-desc">{text.profile.note}</span>
          <button type="button" className="onboarding__button onboarding__button--primary" data-action="onboarding-profile-open" onClick={importProfile}>
            {text.profile.action}
          </button>
          {profileError && <span className="origin-picker__error" role="alert">{profileError}</span>}
        </div>
      )}
      {effectiveOrigin === "bundles" && (
        <div className="origin-picker__panel">
          {bundles.length > 0 ? (
            <>
              <span className="release-act__section-hint">{text.bundles.pickHint}</span>
              <div className="origin-picker__bundles">
                {bundles.map((bundle) => {
                  const on = chosen.includes(bundle.id);
                  const desc = bundleText(bundle.description, locale);
                  return (
                    <button key={bundle.id} type="button" className="origin-picker__bundle" aria-pressed={on} data-onboarding-bundle={bundle.id} onClick={() => toggle(bundle.id)}>
                      <span className="origin-picker__bundle-top">
                        <span className="origin-picker__tick" aria-hidden="true">{on && <Check size={12} strokeWidth={2.6} />}</span>
                        <span className="release-act__card-body">
                          <span className="release-act__card-title">{bundleText(bundle.displayName, locale)}</span>
                          {desc && <span className="release-act__card-desc">{desc}</span>}
                        </span>
                      </span>
                      <span className="release-act__members origin-picker__members" aria-label={t.onboarding.bundle.contains}>
                        {bundle.members.map((member) => (
                          <span key={member.name} className="release-act__member">
                            {bundleText(member.displayName, locale)}
                          </span>
                        ))}
                      </span>
                    </button>
                  );
                })}
              </div>
              <div className="origin-picker__install">
                <span className="release-act__card-desc">
                  {hasFreshChosen ? `${text.bundles.freshNotice} ${text.bundles.note}` : text.bundles.note}
                </span>
                <div className="origin-picker__install-actions">
                  <button
                    type="button"
                    className="onboarding__button onboarding__button--primary"
                    data-action="onboarding-bundle-install"
                    disabled={chosen.length === 0}
                    onClick={installInGuide}
                  >
                    {chosen.length === 0
                      ? text.bundles.pickFirst
                      : runtime.nodeReady
                        ? text.bundles.install(chosen.length)
                        : text.bundles.queueInstall(chosen.length)}
                  </button>
                  <button
                    type="button"
                    className="onboarding__button onboarding__button--quiet"
                    data-action="onboarding-bundle-open"
                    onClick={() => onLeaveForSettings("pluginMarket", chosen.length > 0 ? { bundle: chosen[0], bundles: chosen } : undefined)}
                  >
                    <ExternalLink size={12} aria-hidden="true" />
                    {text.bundles.openMarket}
                  </button>
                </div>
              </div>
            </>
          ) : (
            <div className="origin-picker__empty">
              <span className="release-act__card-desc">
                {runtime.catalogLoading ? text.bundles.loadingCatalog : text.bundles.emptyCatalog}
              </span>
              {runtime.catalogError && <span className="origin-picker__error" role="alert">{runtime.catalogError}</span>}
              <div className="origin-picker__install-actions">
                {runtime.hostConnected && (
                  <button
                    type="button"
                    className="onboarding__button"
                    data-action="onboarding-catalog-refresh"
                    disabled={runtime.catalogLoading}
                    onClick={runtime.refreshCatalog}
                  >
                    <RefreshCw size={12} aria-hidden="true" />
                    {text.bundles.refreshCatalog}
                  </button>
                )}
                <button
                  type="button"
                  className="onboarding__button onboarding__button--quiet"
                  data-action="onboarding-switch-offline"
                  onClick={() => setOrigin("offline")}
                >
                  {text.offline.label}
                </button>
              </div>
            </div>
          )}
          <OnboardingBundleInstaller runtime={runtime} />
        </div>
      )}
      {effectiveOrigin === "offline" && (
        <div className="origin-picker__panel">
          <OnboardingOfflinePanel runtime={runtime} onStartEmptyIsland={onStartEmptyIsland} />
        </div>
      )}
      {effectiveOrigin === "skip" && (
        <div className="origin-picker__panel">
          <span className="release-act__card-desc">{text.offline.emptyIslandDesc}</span>
          <button
            type="button"
            className="onboarding__button onboarding__button--primary"
            data-action="onboarding-skip-empty-island"
            onClick={onStartEmptyIsland}
          >
            {text.offline.emptyIslandAction}
          </button>
        </div>
      )}
    </section>
  );
}
