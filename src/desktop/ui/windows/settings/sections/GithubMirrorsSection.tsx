import { useEffect, useState } from "react";
import { SettingsAdvanced } from "../../../components/settings/SettingsAdvanced";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useErrorText, useTranslation } from "../../../i18n";
import {
  probeGithubMirrors,
  readGithubMirrors,
  saveGithubMirrors,
  type GithubMirrorMode,
  type GithubMirrorSiteView,
  type GithubMirrorsView,
} from "../api";
import "./GithubMirrorsSection.css";

const DEFAULT_VIEW: GithubMirrorsView = {
  enabled: true,
  mode: "auto",
  fixedId: null,
  order: [],
  sites: [],
};

function siteLabel(site: Pick<GithubMirrorSiteView, "id" | "direct">, directName: string): string {
  return site.direct ? directName : site.id;
}

function formatSiteStatus(
  site: GithubMirrorSiteView,
  text: ReturnType<typeof useTranslation>["settings"]["githubMirrors"],
): { kind: "ok" | "error" | "idle"; label: string } {
  if (site.ok === true && typeof site.latencyMs === "number") {
    return { kind: "ok", label: text.latencyMs(site.latencyMs) };
  }
  if (site.ok === false) {
    if (site.error === "timeout") return { kind: "error", label: text.timeout };
    if (typeof site.status === "number") return { kind: "error", label: text.httpError(site.status) };
    return { kind: "error", label: text.unreachable };
  }
  return { kind: "idle", label: text.untested };
}

export function GithubMirrorsSection() {
  const t = useTranslation();
  const errorText = useErrorText();
  const text = t.settings.githubMirrors;
  const [view, setView] = useState<GithubMirrorsView>(DEFAULT_VIEW);
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState<"idle" | "saving" | "probing">("idle");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void readGithubMirrors()
      .then((next) => {
        if (cancelled || !next) return;
        setView(next);
        setLoaded(true);
      })
      .catch((cause: unknown) => {
        if (!cancelled) setError(errorText(cause));
      });
    return () => {
      cancelled = true;
    };
  }, [errorText]);

  const commit = (patch: { enabled?: boolean; mode?: GithubMirrorMode; fixedId?: string | null }) => {
    if (busy !== "idle") return;
    const nextEnabled = patch.enabled ?? view.enabled;
    const nextMode = patch.mode ?? view.mode;
    const defaultFixed = view.sites.find((site) => !site.direct)?.id ?? view.sites[0]?.id ?? null;
    const nextFixedId =
      patch.fixedId !== undefined
        ? patch.fixedId
        : nextMode === "fixed"
          ? view.fixedId ?? defaultFixed
          : view.fixedId;
    setBusy("saving");
    setError(null);
    void saveGithubMirrors({ enabled: nextEnabled, mode: nextMode, fixedId: nextFixedId })
      .then((next) => {
        if (next) {
          setView(next);
          setLoaded(true);
        }
      })
      .catch((cause: unknown) => {
        setError(errorText(cause));
      })
      .finally(() => setBusy("idle"));
  };

  const handleProbe = () => {
    if (busy !== "idle") return;
    setBusy("probing");
    setError(null);
    void probeGithubMirrors()
      .then((next) => {
        if (next) {
          setView(next);
          setLoaded(true);
        }
      })
      .catch((cause: unknown) => {
        setError(errorText(cause));
      })
      .finally(() => setBusy("idle"));
  };

  const testedCount = view.sites.filter((site) => site.ok !== null).length;
  const okCount = view.sites.filter((site) => site.ok === true).length;
  const primaryId = view.order[0] ?? view.sites[0]?.id ?? null;
  const selectedFixedId = view.fixedId ?? view.sites.find((site) => !site.direct)?.id ?? view.sites[0]?.id ?? "";
  const fixedSite = view.sites.find((site) => site.id === selectedFixedId);
  const sitesDescription =
    view.mode === "fixed" && fixedSite
      ? text.sitesHintFixed(siteLabel(fixedSite, text.directName))
      : testedCount > 0
        ? text.sitesHintProbed(okCount, view.sites.length)
        : text.sitesHintIdle;

  const fixedOptions = view.sites.map((site) => {
    const base = siteLabel(site, text.directName);
    const label = site.ok === true && typeof site.latencyMs === "number" ? `${base} (${text.latencyMs(site.latencyMs)})` : base;
    return { value: site.id, label };
  });

  return (
    <SettingsGroup
      title={text.title}
      action={
        view.enabled ? (
          <SettingsLinkButton disabled={busy !== "idle"} onClick={handleProbe}>
            {busy === "probing" ? text.probing : text.probe}
          </SettingsLinkButton>
        ) : undefined
      }
      hint={text.footnote}
    >
      <SettingsToggleRow
        title={text.enabledLabel}
        hint={view.enabled ? text.enabledDescription : text.disabledDescription}
        checked={view.enabled}
        disabled={busy !== "idle"}
        onChange={(checked) => commit({ enabled: checked })}
      />

      {view.enabled ? (
        <>
          <SettingsRow
            title={text.strategyLabel}
            hint={view.mode === "auto" ? text.modeAutoHint : text.modeFixedHint}
            control={
              <SettingsChoice
                value={view.mode}
                ariaLabel={text.strategyLabel}
                disabled={busy !== "idle"}
                options={[
                  { value: "auto", label: text.modeAuto },
                  { value: "fixed", label: text.modeFixed },
                ]}
                onChange={(mode) => commit({ mode })}
              />
            }
          />

          {view.mode === "fixed" && fixedOptions.length > 0 ? (
            <SettingsRow
              title={text.fixedSiteLabel}
              hint={text.fixedSiteDescription}
              control={
                <SettingsSelect
                  value={selectedFixedId}
                  ariaLabel={text.fixedSiteAriaLabel}
                  disabled={busy !== "idle"}
                  options={fixedOptions}
                  onChange={(fixedId) => commit({ fixedId })}
                />
              }
            />
          ) : null}

          {loaded && view.sites.length > 0 ? (
            <SettingsAdvanced label={testedCount > 0 ? text.sitesSummary(okCount, view.sites.length) : text.sitesLabel}>
              <SettingsRow title={text.sitesLabel} description={sitesDescription} searchable={false}>
                <ul className="github-mirrors__list">
                  {view.sites.map((site) => {
                    const status = formatSiteStatus(site, text);
                    const isPrimary = primaryId === site.id;
                    return (
                      <li key={site.id} className="github-mirrors__item" data-site-id={site.id}>
                        <span className="github-mirrors__name-wrap">
                          <span className={`github-mirrors__dot github-mirrors__dot--${status.kind}`} aria-hidden="true" />
                          <span className="github-mirrors__name">{siteLabel(site, text.directName)}</span>
                          {isPrimary ? <span className="github-mirrors__badge">{text.primaryBadge}</span> : null}
                        </span>
                        <span className={`github-mirrors__status github-mirrors__status--${status.kind}`}>
                          {status.label}
                        </span>
                      </li>
                    );
                  })}
                </ul>
              </SettingsRow>
            </SettingsAdvanced>
          ) : null}
        </>
      ) : null}

      {error ? (
        <p className="github-mirrors__error" role="alert">
          {error}
        </p>
      ) : null}
    </SettingsGroup>
  );
}
