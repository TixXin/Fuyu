import { Maximize2 } from "lucide-react";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { useFlash } from "../../../components/settings/useFlash";
import { useLocale, useTranslation } from "../../../i18n";
import { copyCommunityText, openCommunityLink } from "./communityActions.ts";
import { isExpired, type CommunityGroup } from "./communityGroups.ts";
import { CommunityQrImage } from "./CommunityQrImage.tsx";

export function CommunityCard({
  group,
  src,
  imageNote,
  onImageError,
  onImageSlow,
  onRetry,
  onZoom,
}: {
  group: CommunityGroup;
  src: string | null;
  imageNote: string | null;
  onImageError: () => void;
  onImageSlow: () => void;
  onRetry: () => void;
  onZoom: () => void;
}) {
  const text = useTranslation().settings.project.community;
  const { locale } = useLocale();
  const [copy, flashCopy] = useFlash<"copied" | "copyFailed">();
  const expired = isExpired(group);
  const app = text.platforms[group.platform];
  const name = group.name[locale];
  const details = [
    app,
    group.number ? text.number(group.number) : null,
    group.qr && group.expiresAt && !expired ? text.validUntil(group.expiresAt) : null,
  ].filter(Boolean).join(" · ");

  async function copyNumber() {
    if (!group.number) return;
    try {
      await copyCommunityText(group.number);
      flashCopy("copied");
    } catch {
      flashCopy("copyFailed");
    }
  }

  return (
    <article className="community-card" data-community={group.id}>
      <div className={group.qr ? "community-card__layout" : "community-card__layout community-card__layout--plain"}>
        {group.qr && (
          <div className="community-card__qr">
            {expired ? (
              <p className="community-card__notice" role="status">{text.expired}</p>
            ) : src ? (
              <button className="community-card__zoom" type="button" aria-label={text.zoom(name)} title={text.zoomHint} data-community-qr={group.id} onClick={onZoom}>
                <CommunityQrImage src={src} alt={text.qrAlt(name)} size={132} draggable={false} onError={onImageError} onSlow={onImageSlow} />
                <span className="community-card__zoom-badge" aria-hidden="true">
                  <Maximize2 size={12} strokeWidth={2.2} />
                </span>
              </button>
            ) : (
              <div className="community-card__failed" role="status">
                <p className="community-card__notice">{text.imageFailed}</p>
                <SettingsLinkButton onClick={onRetry}>{text.reloadImage}</SettingsLinkButton>
              </div>
            )}
          </div>
        )}
        <div className="community-card__body">
          <h3 className="community-card__name">{name}</h3>
          <p className="community-card__meta">{group.note ? `${group.note[locale]} · ${details}` : details}</p>
          {group.qr && !expired && src && <p className="community-card__caption">{text.scanHint(app)} · {text.zoomHint}</p>}
          {group.qr && !expired && src && imageNote && <p className="community-card__caption">{imageNote}</p>}
          {(group.number || group.link) && (
            <div className="community-card__actions">
              {group.number && <SettingsLinkButton onClick={() => void copyNumber()}>{copy ? text[copy] : text.copyNumber}</SettingsLinkButton>}
              {group.link && <SettingsLinkButton onClick={() => openCommunityLink(group.link ?? "")}>{text.openLink}</SettingsLinkButton>}
            </div>
          )}
        </div>
      </div>
    </article>
  );
}
