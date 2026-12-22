import { useEffect, useState } from "react";
import { Info, KeyRound, LoaderCircle, ShieldAlert, ShieldCheck, TriangleAlert, Users, X } from "lucide-react";
import type { MarketPackageSignature, MarketRevocation, PluginInstallConfirmation } from "@fuyu/plugin-services";
import { Markdown } from "../../components/markdown/Markdown";
import { useLocale, useTranslation } from "../../i18n";
import { PluginCapabilities } from "./PluginCapabilities";
import { iconSources } from "./pluginIconSources";
import { PluginInstallProgress } from "./PluginInstallProgress";
import { PluginLogo } from "./PluginLogo";
import { openHttpUrl } from "./pluginMarketActions";
import { PluginMarketDialog } from "./PluginMarketDialog";
import { formatBytes, localized } from "./pluginMarketModel";
import { restrictedCapabilitiesOf, willInstallRestricted } from "./pluginRestrictedPreview";
import { PublisherAvatar } from "./PublisherAvatar";
import { RevocationUncheckedNote } from "./RevocationUncheckedNote";
import { useInstallProgress } from "./useInstallProgress";
import { useUpdateNotes } from "./useUpdateNotes";
import "./PluginPage.css";
import "./PluginMarket.css";

export interface PendingPluginInstall {
  id: string;
  version: string;
  kind: "install" | "update" | "file";
  confirmation: PluginInstallConfirmation;
  signature?: MarketPackageSignature;
  revocation?: MarketRevocation | null;
  fresh?: boolean;
  publisher?: string;
  firstFromPublisher?: boolean;
  fileName?: string;
  sha256?: string;
  manualAllowed?: boolean;
  icon?: string | null;
  fromVersion?: string | null;
  size?: number | null;
  publishedAt?: string | null;
  requiredPluginNames?: Record<string, string>;
}

const shortHash = (hash: string) => (hash.length > 12 ? `${hash.slice(0, 4)}…${hash.slice(-4)}` : hash);

export function PluginInstallConfirmModal({ pending, busy, error, onConfirm, onCancel }: {
  pending: PendingPluginInstall;
  busy: boolean;
  error: string | null;
  onConfirm: (options?: { trusted?: boolean }) => void;
  onCancel: () => void;
}) {
  const { locale } = useLocale();
  const text = useTranslation().settings.pluginHost.marketPage;
  const copy = text.confirm;
  const { id, version, kind, confirmation, signature, revocation } = pending;
  const [trustOnInstall, setTrustOnInstall] = useState(false);
  useEffect(() => {
    setTrustOnInstall(false);
  }, [id, version, kind]);
  const name = localized(confirmation.displayName, locale, id);
  const description = localized(confirmation.description, locale, "");
  const fileRevoked = kind === "file" && revocation?.level === "disable";
  const fileBlocked = kind === "file" && (Boolean(signature?.blocked) || fileRevoked);
  const fileRevokedReason = fileRevoked && revocation?.reasons?.[0] ? localized(revocation.reasons[0], locale, "") : "";
  const fileOfficialBlockedBody = signature?.status === "missing"
    ? signature.reason === "no-market-index"
      ? copy.fileOfficialBlockedNoIndex
      : signature.reason === "revocations-missing"
        ? copy.fileOfficialBlockedRevocationsMissing
        : signature.reason === "revocations-stale"
          ? copy.fileOfficialBlockedRevocationsStale
          : copy.fileOfficialBlockedMissing
    : copy.fileOfficialBlockedMismatch;
  const fileVerified = kind === "file" && (signature?.status === "verified-market" || signature?.status === "verified-author");
  const fileMismatch = kind === "file" && !fileBlocked && signature?.status === "mismatch";
  const keyChanged = kind === "update" && Boolean(confirmation.trustChange);
  const firstTime = kind === "install" && Boolean(pending.firstFromPublisher) && !confirmation.official;
  const restrictedByDefault = willInstallRestricted({ kind, confirmation, signature });
  const runsUnlimited = !restrictedByDefault || trustOnInstall;
  const restrictedItems = restrictedByDefault ? restrictedCapabilitiesOf(confirmation) : [];
  const title = kind === "file" ? copy.file(name) : kind === "update" ? copy.update(name, version) : copy.install(name);
  const origin = kind === "file" ? undefined : confirmation.origin;
  const source = confirmation.official ? copy.official : kind === "file" ? copy.localFile : origin ? copy.teamSourceLine(origin.name) : pending.publisher || copy.localFile;
  const confirmLabel = restrictedByDefault && trustOnInstall
    ? copy.restricted.confirmTrustInstall
    : kind === "file"
      ? (fileVerified ? copy.confirmInstall : copy.confirmFile)
      : keyChanged
        ? copy.confirmKey
        : kind === "update"
          ? copy.confirmUpdate
          : firstTime
            ? copy.confirmTrust
            : copy.confirmInstall;
  const fromMarket = kind !== "file";
  const progress = useInstallProgress(id, busy && fromMarket);
  const notes = useUpdateNotes(id, kind === "update" ? pending.fromVersion : null, version);
  const showsPublisher = fromMarket && !confirmation.official && !origin && Boolean(pending.publisher);
  const requiredPlugins = confirmation.requiredPlugins ?? [];
  const joinList = (list: readonly string[]) => list.join(locale === "en" ? ", " : "、");

  return (
    <PluginMarketDialog label={title} size="small" busy={busy} onClose={onCancel} data={{ "data-install-modal": id, "data-install-kind": kind }}>
      <div className="plugin-dialog__head">
        <PluginLogo sources={iconSources(pending.icon)} title={name} size="lg" />
        <div className="plugin-dialog__heading">
          <span className="plugin-dialog__title market-dialog__title">{title}</span>
          <span className="plugin-dialog__sub market-publisher-line">
            {showsPublisher ? <PublisherAvatar login={pending.publisher} /> : null}
            <span>{`${source} · ${id}`}</span>
          </span>
        </div>
        <div className="plugin-dialog__head-actions">
          <button className="plugin-icon-btn" type="button" disabled={busy} aria-label={text.detail.close} title={text.detail.close} onClick={onCancel}>
            <X size={15} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
      <div className="plugin-dialog__body">
        {description ? <p className="plugin-dialog__desc">{description}</p> : null}
        {kind === "file" ? (
          <>
            {fileRevoked ? (
              <div className="plugin-callout plugin-callout--bad" role="alert" data-callout="file-revoked">
                <ShieldAlert size={15} strokeWidth={2.2} aria-hidden="true" />
                <div>
                  <b>{copy.fileRevokedTitle}</b>
                  <br />
                  {fileRevokedReason ? copy.fileRevokedBodyWithReason(fileRevokedReason) : copy.fileRevokedBody}
                </div>
              </div>
            ) : fileBlocked ? (
              <div className="plugin-callout plugin-callout--bad" role="alert" data-callout="official-bad-signature" data-signature-status={signature?.status} data-signature-reason={signature?.reason ?? undefined}>
                <ShieldAlert size={15} strokeWidth={2.2} aria-hidden="true" />
                <div>
                  <b>{copy.fileOfficialBlockedTitle}</b>
                  <br />
                  {fileOfficialBlockedBody}
                </div>
              </div>
            ) : fileVerified ? (
              <div className="plugin-callout plugin-callout--info" data-callout="signature-verified" data-signature-status={signature?.status}>
                <ShieldCheck size={15} strokeWidth={2.2} aria-hidden="true" />
                <div>
                  <b>{signature?.status === "verified-market" ? copy.fileVerifiedMarketTitle : copy.fileVerifiedAuthorTitle}</b>
                  <br />
                  {signature?.status === "verified-market"
                    ? copy.fileVerifiedMarketBody(signature.keyId ?? "")
                    : copy.fileVerifiedAuthorBody(signature?.keyId ?? "")}
                </div>
              </div>
            ) : fileMismatch ? (
              <div className="plugin-callout plugin-callout--warn" data-callout="unreviewed" data-signature-status="mismatch">
                <TriangleAlert size={15} strokeWidth={2.2} aria-hidden="true" />
                <div><b>{copy.fileMismatchTitle}</b><br />{pending.fileName ? copy.fileMismatchBody(pending.fileName) : copy.fileMismatchBodyUnknown}</div>
              </div>
            ) : (
              <div className="plugin-callout plugin-callout--warn" data-callout="unreviewed" data-signature-status="missing">
                <TriangleAlert size={15} strokeWidth={2.2} aria-hidden="true" />
                <div><b>{copy.fileTitle}</b><br />{pending.fileName ? copy.fileBody(pending.fileName) : copy.fileBodyUnknown}</div>
              </div>
            )}
            <div className="plugin-facts">
              <div><span>{copy.facts.version}</span><b>{`v${version}`}</b></div>
              {pending.sha256 ? <div><span>{copy.facts.sha256}</span><b className="market-mono" title={pending.sha256}>{shortHash(pending.sha256)}</b></div> : null}
            </div>
            {!fileBlocked && confirmation.signerChanged ? (
              <div className="plugin-callout plugin-callout--warn" role="alert" data-callout="signer-changed">
                <KeyRound size={15} strokeWidth={2.2} aria-hidden="true" />
                <div><b>{copy.signerChangedTitle}</b><br />{copy.signerChangedBody}</div>
              </div>
            ) : null}
            {fileBlocked ? null : (
              <p className="plugin-callout" data-callout="manual">
                <Info size={15} strokeWidth={2.2} aria-hidden="true" />
                <span>{pending.manualAllowed ? copy.manualOn : copy.manualOff}</span>
              </p>
            )}
          </>
        ) : null}
        {origin ? (
          <div className="plugin-callout plugin-callout--warn" data-callout="team-source" data-source-id={origin.id}>
            <Users size={15} strokeWidth={2.2} aria-hidden="true" />
            <div><b>{copy.teamSourceTitle(origin.name)}</b><br />{copy.teamSourceBody}</div>
          </div>
        ) : null}
        {keyChanged ? (
          <div className="plugin-callout plugin-callout--warn" data-callout="key" data-trust-change={confirmation.trustChange}>
            <KeyRound size={15} strokeWidth={2.2} aria-hidden="true" />
            <div><b>{copy.keyTitle}</b><br />{copy.keyBody}</div>
          </div>
        ) : null}
        {firstTime ? (
          <div className="plugin-callout plugin-callout--info" data-callout="first">
            <ShieldCheck size={15} strokeWidth={2.2} aria-hidden="true" />
            <div><b>{copy.firstTitle(pending.publisher ?? id)}</b><br />{copy.firstBody}</div>
          </div>
        ) : null}
        {fromMarket ? (
          <div className="plugin-facts" data-install-facts>
            <div><span>{copy.facts.version}</span><b>{kind === "update" && pending.fromVersion ? copy.versionChange(pending.fromVersion, version) : `v${version}`}</b></div>
            {typeof pending.size === "number" && pending.size > 0 ? <div><span>{copy.facts.size}</span><b>{formatBytes(pending.size)}</b></div> : null}
            {pending.publishedAt ? <div><span>{copy.facts.published}</span><b>{pending.publishedAt.slice(0, 10)}</b></div> : null}
          </div>
        ) : null}
        {fileBlocked ? null : <PluginCapabilities caps={confirmation} note={false} />}
        {!fileBlocked && requiredPlugins.length > 0 ? (
          <div className={fromMarket ? "plugin-callout plugin-callout--info" : "plugin-callout plugin-callout--warn"} data-callout={fromMarket ? "required-plugins" : "missing-required-plugins"}>
            {fromMarket ? <Info size={15} strokeWidth={2.2} aria-hidden="true" /> : <TriangleAlert size={15} strokeWidth={2.2} aria-hidden="true" />}
            <div>
              <b>{fromMarket ? copy.requiredPluginsTitle : copy.fileRequiredPluginsTitle}</b>
              <br />
              {fromMarket ? copy.requiredPluginsBody : copy.fileRequiredPluginsBody}
              <ul className="plugin-dependents__list" data-required-plugins-list>
                {requiredPlugins.map((depId) => {
                  const depName = pending.requiredPluginNames?.[depId] ?? depId;
                  return (
                    <li key={depId} className="plugin-dependents__item" data-required-plugin={depId}>
                      <span className="plugin-dependents__name">{depName}</span>
                      {depName !== depId ? <span className="plugin-dependents__meta">{depId}</span> : null}
                    </li>
                  );
                })}
              </ul>
            </div>
          </div>
        ) : null}
        {restrictedByDefault ? (
          <section className="market-restricted" data-callout="restricted-preview">
            <div className="market-restricted__head">
              <ShieldAlert size={15} strokeWidth={2.2} aria-hidden="true" />
              <div>
                <b>{copy.restricted.title}</b>
                <p>{copy.restricted.body}</p>
              </div>
            </div>
            {restrictedItems.length > 0 ? (
              <div className="market-restricted__caps" data-restricted-caps>
                <span className="market-restricted__sub">{copy.restricted.disabledHeading}</span>
                <ul>
                  {restrictedItems.map((item) => (
                    <li key={item.kind} data-restricted-kind={item.kind} title={joinList(item.detail)}>
                      <b>{copy.restricted.kinds[item.kind]}</b>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
            <label className="market-restricted__trust" data-trust-install-toggle>
              <input
                type="checkbox"
                checked={trustOnInstall}
                disabled={busy}
                onChange={(event) => setTrustOnInstall(event.target.checked)}
              />
              <span>
                <b>{copy.restricted.trustToggle}</b>
                <small>{copy.restricted.trustHint}</small>
              </span>
            </label>
          </section>
        ) : null}
        {notes ? (
          <section className="market-notes" data-update-notes={notes.loading ? "loading" : notes.body ? "ready" : "none"}>
            <h4 className="market-notes__title">{copy.notes.title}</h4>
            {notes.loading ? <p className="market-notes__status">{copy.notes.loading}</p> : notes.body ? <Markdown className="market-notes__body market-markdown" text={notes.body} onOpenLink={openHttpUrl} /> : <p className="market-notes__status">{copy.notes.none}</p>}
          </section>
        ) : null}
        {fromMarket ? <RevocationUncheckedNote sourceId={origin?.id} /> : null}
        {pending.fresh && kind !== "file" ? (
          <p className="plugin-callout" data-callout="fresh">
            <Info size={15} strokeWidth={2.2} aria-hidden="true" />
            <span>{kind === "update" ? copy.freshUpdate : copy.freshInstall}</span>
          </p>
        ) : null}
        {runsUnlimited ? <p className="plugin-foot" data-install-note>{copy.securityNote}</p> : null}
        {busy && fromMarket ? <PluginInstallProgress progress={progress} /> : null}
        {error ? <p className="plugin-callout plugin-callout--bad" role="alert">{error}</p> : null}
      </div>
      <div className="plugin-dialog__foot">
        <span className="plugin-dialog__grow" />
        <button className="plugin-btn" type="button" disabled={busy} data-autofocus onClick={onCancel}>
          {fileBlocked ? text.detail.close : kind === "update" ? copy.notNow : copy.cancel}
        </button>
        {fileBlocked ? null : (
          <button
            className="plugin-btn plugin-btn--primary"
            type="button"
            disabled={busy}
            data-action="confirm-install"
            onClick={() => onConfirm(restrictedByDefault && trustOnInstall ? { trusted: true } : undefined)}
          >
            {busy ? <LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" /> : null}
            {busy ? copy.installing : confirmLabel}
          </button>
        )}
      </div>
    </PluginMarketDialog>
  );
}
