import { useLayoutEffect, useState, type RefObject } from "react";
import { X } from "lucide-react";
import { CommunityQrImage } from "../../features/updater/community/CommunityQrImage";
import { groupsFor, isExpired } from "../../features/updater/community/communityGroups";
import { useCommunityImages } from "../../features/updater/community/useCommunityImages";
import { useCommunityList } from "../../features/updater/community/useCommunityList";
import { useLocale, useTranslation } from "../../i18n";
import "./WechatCommunityCorner.css";

export function WechatCommunityCorner({
  cornerRef,
  visible,
  zoomed,
  onZoomChange,
  onBoundsChange,
}: {
  cornerRef: RefObject<HTMLDivElement | null>;
  visible: boolean;
  zoomed: boolean;
  onZoomChange: (open: boolean) => void;
  onBoundsChange?: () => void;
}) {
  const { locale } = useLocale();
  const { onboarding, localeTag } = useTranslation();
  const text = onboarding.community;
  const { state } = useCommunityList();
  const [collapsed, setCollapsed] = useState(false);
  const images = useCommunityImages(state.status === "ready" ? state.list : null, state.status === "ready" && state.savedAt !== null);

  const candidates = state.status === "ready" ? groupsFor(state.list.groups, locale) : [];
  const wechat = candidates.find((group) => group.platform === "wechat" && group.qr && !isExpired(group));
  const qrUrl = wechat ? images.srcOf(wechat) : null;
  const shown = visible && Boolean(qrUrl);
  const savedAt = wechat ? images.savedAtOf(wechat) : null;
  const savedNote = savedAt === null ? null : text.savedAt(new Date(savedAt).toLocaleString(localeTag, { dateStyle: "medium", timeStyle: "short" }));

  useLayoutEffect(() => {
    onBoundsChange?.();
  }, [shown, collapsed, savedNote, onBoundsChange]);

  if (!shown || !wechat || !qrUrl) return null;

  const groupName = wechat.name[locale] || text.title;

  return (
    <>
      <div
        ref={cornerRef}
        className={collapsed ? "wechat-corner wechat-corner--collapsed" : "wechat-corner"}
        role="button"
        tabIndex={0}
        aria-label={collapsed ? text.collapsed : `${groupName} · ${text.sub}`}
        onClick={() => {
          if (collapsed) setCollapsed(false);
          else onZoomChange(true);
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            if (collapsed) setCollapsed(false);
            else onZoomChange(true);
          }
        }}
      >
        {collapsed ? (
          <>
            <span className="wechat-corner__dot" aria-hidden="true" />
            <span className="wechat-corner__collapsed-label">{text.collapsed}</span>
          </>
        ) : (
          <>
            <span className="wechat-corner__head">
              <span className="wechat-corner__title">
                <span className="wechat-corner__dot" aria-hidden="true" />
                {groupName}
              </span>
              <button
                type="button"
                className="wechat-corner__hide"
                onClick={(event) => {
                  event.stopPropagation();
                  setCollapsed(true);
                  onZoomChange(false);
                }}
              >
                {text.hide}
              </button>
            </span>
            <span className="wechat-corner__qr">
              <CommunityQrImage src={qrUrl} alt={text.qrAlt} size={128} onError={() => images.fail(wechat)} onSlow={() => images.slow(wechat)} />
            </span>
            <span className="wechat-corner__sub">{text.sub}</span>
            {savedNote && <span className="wechat-corner__sub">{savedNote}</span>}
          </>
        )}
      </div>

      {zoomed && (
        <div
          className="wechat-lightbox"
          role="dialog"
          aria-modal="true"
          aria-label={text.modalTitle}
          onClick={(event) => {
            if (event.target === event.currentTarget) onZoomChange(false);
          }}
        >
          <div className="wechat-lightbox__card">
            <button type="button" className="wechat-lightbox__close" aria-label={text.close} onClick={() => onZoomChange(false)}>
              <X size={16} strokeWidth={1.8} aria-hidden="true" />
            </button>
            <div className="wechat-lightbox__title">
              <span className="wechat-corner__dot" aria-hidden="true" />
              {text.modalTitle}
            </div>
            <div className="wechat-lightbox__img">
              <img src={qrUrl} alt={text.qrAlt} width={320} height={320} onError={() => images.fail(wechat)} />
            </div>
            <p className="wechat-lightbox__hint">
              {text.modalHint}
              {wechat.expiresAt ? ` · ${text.validUntil(wechat.expiresAt)}` : ""}
              {savedNote ? ` · ${savedNote}` : ""}
            </p>
          </div>
        </div>
      )}
    </>
  );
}
