import type { CSSProperties } from "react";
import type { DesktopArrangeGuide } from "../../features/desktop-widgets/arrange";
import type { DesktopArrangePreview } from "./useDesktopArrangement";

function guideStyle(guide: DesktopArrangeGuide): CSSProperties {
  return guide.axis === "x"
    ? { left: guide.at, top: guide.from, height: Math.max(0, guide.to - guide.from) }
    : { top: guide.at, left: guide.from, width: Math.max(0, guide.to - guide.from) };
}

export function DesktopArrangeOverlay({ preview }: { preview: DesktopArrangePreview | null }) {
  if (!preview) return null;
  const { rect } = preview;
  const showGhost = preview.moved || preview.rejected;
  return (
    <div className="desktop-widgets-arrange" aria-hidden="true" data-arrange-for={preview.id}>
      {showGhost ? (
        <div
          className="desktop-widgets-arrange__ghost"
          data-ghost={preview.rejected ? "rejected" : "moved"}
          style={{ left: rect.x, top: rect.y, width: rect.width, height: rect.height }}
        />
      ) : null}
      {preview.guides.map((guide) => (
        <div
          key={`${guide.axis}:${guide.at}`}
          className="desktop-widgets-arrange__guide"
          data-axis={guide.axis}
          data-kind={guide.kind}
          style={guideStyle(guide)}
        />
      ))}
    </div>
  );
}
