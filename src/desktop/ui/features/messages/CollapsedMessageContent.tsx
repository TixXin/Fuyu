import { useEffect, useRef, useState, type ReactNode } from "react";
import { isImSource } from "./im-sources/imSourcesState";
import { MessageSourceIcon } from "./MessageSourceIcon";
import { messagePreviewText, previewBody, type MessagePreview } from "./messagePreview";
import { useSummaryFit } from "./island/useSummaryFit";
import { useTranslation } from "../../i18n";
import "./CollapsedMessageContent.css";

type ContentTransition = {
  key: string;
  current: MessagePreview | null;
  previous: MessagePreview | null | undefined;
  version: number;
  animated: boolean;
  previousAnimated: boolean;
  fresh: boolean;
};

const ENTERED_MEMORY = 16;
const entered: string[] = [];

function rememberEntered(key: string) {
  if (entered.includes(key)) return;
  entered.push(key);
  if (entered.length > ENTERED_MEMORY) entered.shift();
}

function MessageContent({ preview, bodyOnly }: { preview: MessagePreview; bodyOnly: boolean }) {
  const t = useTranslation();
  const richIm = preview.source !== "plugin" && isImSource(preview.source) && preview.kind !== "flash";
  if (bodyOnly) {
    const ownBody = preview.source === "qq" || richIm || (preview.source === "wechat" && preview.chat) || (preview.source === "plugin" && preview.body.trim());
    const body = ownBody ? previewBody(preview.body) || t.messages.newMessage : messagePreviewText(preview, t.messages);
    return <span className="island-message-preview__body">{body}</span>;
  }
  return <>
    <MessageSourceIcon source={preview.source} size={16} account={preview.account} iconUrl={preview.iconUrl} />
    {preview.source === "qq" || richIm || (preview.source === "plugin" && preview.body.trim()) ? (
      <span className="island-message-preview__text">
        <strong className="island-message-preview__sender">{preview.title.trim() || (preview.source === "qq" ? "QQ" : t.messages.sourceLabels[preview.source])}</strong>
        <span className="island-message-preview__separator" aria-hidden="true">·</span>
        <span className="island-message-preview__body">{previewBody(preview.body) || t.messages.newMessage}</span>
      </span>
    ) : (
      <span className="island-message-preview__body">{messagePreviewText(preview, t.messages)}</span>
    )}
  </>;
}

export function CollapsedMessageContent({
  preview,
  enabled,
  bodyOnly = false,
  grow = false,
  children,
}: {
  preview: MessagePreview | null;
  enabled: boolean;
  bodyOnly?: boolean;
  grow?: boolean;
  children: ReactNode;
}) {
  const t = useTranslation();
  const current = enabled ? preview : null;
  const key = current ? JSON.stringify([current.source, current.receivedAt, current.title, current.body]) : "idle";
  const [transition, setTransition] = useState<ContentTransition>({ key, current, previous: undefined, version: 0, animated: false, previousAnimated: false, fresh: false });

  if (key !== transition.key || (!enabled && (transition.previous !== undefined || transition.animated))) {
    const fresh = current !== null && !entered.includes(key);
    const animated = enabled && (current ? fresh : transition.fresh);
    setTransition({
      key, current, previous: animated ? transition.current : undefined, version: transition.version + 1,
      animated, previousAnimated: transition.animated, fresh,
    });
  }

  const { current: shown, key: shownKey } = transition;
  useEffect(() => {
    if (shown) rememberEntered(shownKey);
  }, [shown, shownKey]);

  const rowRef = useRef<HTMLSpanElement>(null);
  const { wrap, scroll } = useSummaryFit(rowRef, current ? key : null, grow && !bodyOnly && current !== null);
  const { previous, version } = transition;
  const moving = previous !== undefined;
  const settle = () => setTransition((state) => {
    if (state.version !== version) return state;
    const clearAnimated = !current || wrap;
    if (state.previous === undefined && (!clearAnimated || !state.animated)) return state;
    return { ...state, previous: undefined, ...(clearAnimated ? { animated: false } : {}) };
  });
  const finishTextEnter = () => setTransition((state) => state.version === version && (state.previous !== undefined || state.animated)
    ? { ...state, previous: undefined, animated: false } : state);

  useEffect(() => {
    if (!moving && !transition.animated) return;
    const finish = () => setTransition((state) => state.version === version && (state.previous !== undefined || state.animated)
      ? { ...state, previous: undefined, animated: false } : state);
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      finish();
      return;
    }
    const timer = window.setTimeout(finish, 720);
    return () => window.clearTimeout(timer);
  }, [moving, transition.animated, version]);

  const label = current ? t.messages.qqPreview(t.messages.sourceLabels[current.source], messagePreviewText(current, t.messages)) : undefined;
  const row = (message: MessagePreview | null) => message ? <MessageContent preview={message} bodyOnly={bodyOnly} /> : children;

  return (
    <span className="island__summary" role="status" aria-live="polite" aria-atomic="true" aria-label={label}
      data-direction={current ? "message" : "restore"}>
      {moving && (
        <span key={version - 1} className="island__summary-layer island__summary-layer--outgoing" aria-hidden="true">
          <span className={`island__summary-row${transition.previousAnimated ? " island__summary-row--animated" : ""}${previous ? " island-message-preview" : ""}`}>
            {row(previous)}
          </span>
        </span>
      )}
      <span key={version} className={`island__summary-layer${moving ? " island__summary-layer--incoming" : ""}`}>
        <span ref={rowRef} className={`island__summary-row${transition.animated ? " island__summary-row--animated" : ""}${current ? " island-message-preview" : ""}${wrap ? " island-message-preview--wrap" : ""}${scroll ? " island-message-preview--scroll" : ""}`}
          onAnimationEnd={(event) => {
            if (event.target === event.currentTarget) settle();
            else if (event.animationName === "islandMessageTextEnter") finishTextEnter();
          }}>
          {row(current)}
        </span>
      </span>
    </span>
  );
}
