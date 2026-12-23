import { useEffect, useRef, type KeyboardEvent, type MouseEvent } from "react";
import { createPortal } from "react-dom";
import { ChevronLeft, ChevronRight, Copy, X } from "lucide-react";
import { useFlash } from "../../../components/settings/useFlash";
import { useLocale, useTranslation } from "../../../i18n";
import { copyCommunityImage } from "./communityActions.ts";
import type { CommunityGroup } from "./communityGroups.ts";
import "./CommunityQrViewer.css";

export function CommunityQrViewer({
  groups,
  index,
  srcOf,
  onImageError,
  onIndex,
  onClose,
}: {
  groups: readonly CommunityGroup[];
  index: number;
  srcOf: (group: CommunityGroup) => string | null;
  onImageError: (group: CommunityGroup) => void;
  onIndex: (next: number) => void;
  onClose: () => void;
}) {
  const text = useTranslation().settings.project.community;
  const { locale } = useLocale();
  const viewerRef = useRef<HTMLDivElement>(null);
  const [copied, flashCopied] = useFlash<"imageCopied" | "imageCopyFailed">();
  const group = groups[index];
  const many = groups.length > 1;
  const src = group ? srcOf(group) : null;

  useEffect(() => {
    viewerRef.current?.querySelector<HTMLElement>("[data-autofocus]")?.focus();
  }, []);

  useEffect(() => {
    flashCopied(null);
  }, [index, flashCopied]);

  if (!group) return null;
  const name = group.name[locale];
  const app = text.platforms[group.platform];

  const step = (delta: number) => onIndex(Math.min(groups.length - 1, Math.max(0, index + delta)));

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
    } else if (many && (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
      event.preventDefault();
      event.stopPropagation();
      step(event.key === "ArrowRight" ? 1 : -1);
    } else if (event.key === "Tab") {
      event.stopPropagation();
      const items = [...(viewerRef.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
      if (items.length === 0) return;
      const at = items.indexOf(document.activeElement as HTMLButtonElement);
      event.preventDefault();
      items[(at + (event.shiftKey ? items.length - 1 : 1)) % items.length].focus();
    }
  };

  const closeFromBackdrop = (event: MouseEvent<HTMLDivElement>) => {
    if (event.target !== event.currentTarget) return;
    event.preventDefault();
    onClose();
  };

  async function copyImage() {
    if (!src) return;
    try {
      await copyCommunityImage(src);
      flashCopied("imageCopied");
    } catch {
      flashCopied("imageCopyFailed");
    }
  }

  return createPortal(
    <div className="community-viewer" onMouseDown={closeFromBackdrop}>
      <div ref={viewerRef} className="community-viewer__card" role="dialog" aria-modal="true" aria-label={text.qrAlt(name)} data-community-viewer={group.id} onKeyDown={onKeyDown}>
        <div className="community-viewer__bar">
          <span className="community-viewer__position">{many ? text.position(index + 1, groups.length) : null}</span>
          <button className="community-viewer__icon" type="button" aria-label={text.close} title={text.close} data-autofocus onClick={onClose}>
            <X size={16} strokeWidth={2} aria-hidden="true" />
          </button>
        </div>
        <div className="community-viewer__stage">
          {many ? (
            <button className="community-viewer__icon" type="button" aria-label={text.prev} title={text.prev} disabled={index === 0} data-viewer-step="prev" onClick={() => step(-1)}>
              <ChevronLeft size={18} strokeWidth={2} aria-hidden="true" />
            </button>
          ) : <span />}
          <div className="community-viewer__qr">
            {src ? <img key={src} src={src} alt={text.qrAlt(name)} draggable={false} onError={() => onImageError(group)} /> : <p role="status">{text.imageFailed}</p>}
          </div>
          {many ? (
            <button className="community-viewer__icon" type="button" aria-label={text.next} title={text.next} disabled={index === groups.length - 1} data-viewer-step="next" onClick={() => step(1)}>
              <ChevronRight size={18} strokeWidth={2} aria-hidden="true" />
            </button>
          ) : <span />}
        </div>
        <div className="community-viewer__info">
          <h2 className="community-viewer__name">{name}</h2>
          <p className="community-viewer__hint">{text.viewerHint(app)}</p>
          {group.expiresAt && <p className="community-viewer__hint">{text.validUntil(group.expiresAt)}</p>}
        </div>
        <button className="community-viewer__copy" type="button" disabled={!src} data-community-copy-image onClick={() => void copyImage()}>
          <Copy size={14} strokeWidth={2} aria-hidden="true" />
          <span aria-live="polite">{copied ? text[copied] : text.copyImage}</span>
        </button>
      </div>
    </div>,
    document.querySelector(".settings-stage") ?? document.body,
  );
}
