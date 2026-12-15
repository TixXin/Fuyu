import {
  useEffect,
  useRef,
  useState,
  type AnimationEvent,
  type CSSProperties,
  type MouseEvent as ReactMouseEvent,
  type Ref,
} from "react";
import { X } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { copyMessageText } from "../../../lib/api";
import type { BannerMotionPlan } from "../../../lib/theme/bannerMotion";
import { notificationCopyableText } from "../messageCopy";
import { MessageSourceIcon } from "../MessageSourceIcon";
import { messagePreviewText, previewBody } from "../messagePreview";
import type { BannerPhase } from "./bannerLifecycle";
import { bannerClock, bannerKey, type BannerState } from "./bannerMessages";
import "./MessageBanner.css";

export function MessageBanner({
  banner,
  phase = "open",
  motion,
  instance,
  bannerRef,
  onOpen,
  onClose,
  onAction,
  onEnterEnd,
  onCloseEnd,
}: {
  banner: BannerState;
  phase?: BannerPhase;
  motion?: BannerMotionPlan;
  instance?: number;
  bannerRef?: Ref<HTMLDivElement>;
  onOpen: () => void;
  onClose: () => void;
  onAction: (id: string) => void;
  onEnterEnd?: () => void;
  onCloseEnd?: () => void;
}) {
  const t = useTranslation().messages;
  const { message, more } = banner;
  const currentKey = bannerKey(message);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const copyTimerRef = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(copyTimerRef.current), []);

  const isClosing = phase === "closing";
  const motionMode = motion?.mode ?? "fade";
  const isFlash = message.kind === "flash";
  const isBadge = message.kind === "badge";
  const fallbackTitle = message.source === "qq" ? "QQ" : t.sourceLabels[message.source];
  const title = isFlash ? fallbackTitle : message.title.trim() || fallbackTitle;
  const plainWeChat = message.source === "wechat" && !message.chat;
  const body = isFlash ? t.newReminder
    : message.source === "plugin" ? previewBody(message.body)
      : message.source === "qqMail" ? previewBody(message.body) || t.newMail
        : previewBody(message.body) || t.newMessage;
  const copyable = plainWeChat || isFlash || isBadge ? "" : notificationCopyableText(message.title, message.body);
  const copied = copiedKey === currentKey;

  const handleContextMenu = (event: ReactMouseEvent<HTMLButtonElement>) => {
    if (isClosing || event.defaultPrevented || !copyable) return;
    event.preventDefault();
    void copyMessageText(copyable).then(() => {
      setCopiedKey(currentKey);
      window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = window.setTimeout(() => setCopiedKey((current) => (current === currentKey ? null : current)), 1200);
    }).catch(() => undefined);
  };

  const handleRootAnimationEnd = (event: AnimationEvent<HTMLDivElement>) => {
    if (event.target !== event.currentTarget || motionMode !== "fade") return;
    if (event.animationName === "message-banner-fade-in") onEnterEnd?.();
    else if (event.animationName === "message-banner-fade-out") onCloseEnd?.();
  };

  const handleSurfaceAnimationEnd = (event: AnimationEvent<HTMLDivElement>) => {
    if (event.target !== event.currentTarget || motionMode !== "linked") return;
    if (event.animationName === "message-banner-surface-in") onEnterEnd?.();
    else if (event.animationName === "message-banner-surface-out") onCloseEnd?.();
  };

  return (
    <div
      className={`message-banner message-banner--${message.source}${isClosing ? " message-banner--closing" : ""}`}
      data-banner-phase={phase}
      data-banner-motion={motionMode}
      data-banner-instance={instance}
      style={motion?.bannerStyle as CSSProperties | undefined}
      ref={bannerRef}
      role="status"
      aria-live="polite"
      aria-hidden={isClosing || undefined}
      onAnimationEnd={handleRootAnimationEnd}
    >
      <div className="message-banner__bridge" aria-hidden="true" />
      <div className="message-banner__surface" aria-hidden="true" onAnimationEnd={handleSurfaceAnimationEnd} />
      <div className="message-banner__content">
        <button
          className="message-banner__main"
          type="button"
          disabled={isClosing}
          aria-label={t.openPreview(messagePreviewText(message, t), t.sourceLabels[message.source])}
          onClick={isClosing ? undefined : onOpen}
          onContextMenu={handleContextMenu}
        >
          <MessageSourceIcon source={message.source} size={20} account={message.account} iconUrl={message.iconUrl} />
          <span className="message-banner__text">
            <span className="message-banner__head">
              <strong className="message-banner__title">{title}</strong>
              {copied
                ? <span className="message-banner__copied">{t.copied}</span>
                : <time className="message-banner__time" dateTime={new Date(message.receivedAt).toISOString()}>{bannerClock(message.receivedAt)}</time>}
            </span>
            {body && <span className="message-banner__body">{body}</span>}
            {more > 0 && <span className="message-banner__more">{t.banner.more(more)}</span>}
          </span>
        </button>
        <button className="message-banner__close" type="button" disabled={isClosing} aria-label={t.banner.close} onClick={isClosing ? undefined : onClose}>
          <X size={14} strokeWidth={2} aria-hidden="true" />
        </button>
        {message.actions.length > 0 && (
          <div className="message-banner__actions" role="group" aria-label={t.banner.actions}>
            {message.actions.map((action) => (
              <button className="message-banner__action" type="button" disabled={isClosing} key={action.id} onClick={isClosing ? undefined : () => onAction(action.id)}>
                {action.title}
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
