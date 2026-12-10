import type { CSSProperties } from "react";
import { Markdown } from "../../../components/markdown/Markdown";
import { openAgentLink } from "../api";
import { useNoticeScroll } from "./useNoticeScroll";
import "./NoticeMessage.css";

export function NoticeMessage({
  text,
  lines,
  hoverLines = 24,
  maxHeight = 0,
  expanded = false,
  markdown,
}: {
  text: string;
  lines: number;
  hoverLines?: number;
  maxHeight?: number;
  expanded?: boolean;
  markdown: boolean;
}) {
  const scroll = useNoticeScroll(text);
  const { can, fadeTop, fadeBottom, scrolling, dragging, thumb } = scroll.state;
  const style: Record<string, string | number> = {
    "--notice-lines": lines,
    "--notice-hover-lines": hoverLines,
  };
  if (maxHeight > 0) style["--notice-cap-height"] = `${maxHeight}px`;
  return (
    <div
      className={`agent-notice-message${can ? " agent-notice-message--scrolls" : ""}${expanded ? " agent-notice-message--expanded" : ""}`}
      style={style as CSSProperties}
    >
      <div
        ref={scroll.ref}
        className="agent-notice-message__text"
        data-fade-top={fadeTop || undefined}
        data-fade-bottom={fadeBottom || undefined}
        onScroll={scroll.onScroll}
      >
        {markdown ? <Markdown text={text} onOpenLink={openAgentLink} className="agent-notice-message__markdown" /> : <p className="agent-notice-message__plain">{text}</p>}
      </div>
      {can && (
        <i
          className={`agent-notice-message__thumb${scrolling ? " agent-notice-message__thumb--on" : ""}${dragging ? " agent-notice-message__thumb--drag" : ""}`}
          style={{ height: thumb.height, transform: `translateY(${thumb.offset}px)` }}
          aria-hidden="true"
          onPointerDown={scroll.onThumbPointerDown}
        />
      )}
    </div>
  );
}
