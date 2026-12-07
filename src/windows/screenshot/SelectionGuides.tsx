import type { Point, Size } from "../../features/screenshot/selection";

type Area = Point & Size;

export function SelectionGuides({ pointer, area }: { pointer: Point | null; area: Area | null }) {
  return (
    <>
      {pointer && (
        <>
          <div className="screenshot-overlay__guide screenshot-overlay__guide--h" style={{ top: pointer.y }} />
          <div className="screenshot-overlay__guide screenshot-overlay__guide--v" style={{ left: pointer.x }} />
        </>
      )}
      {area && (
        <>
          <div className="screenshot-overlay__guide screenshot-overlay__guide--h" style={{ top: area.y }} />
          <div className="screenshot-overlay__guide screenshot-overlay__guide--h" style={{ top: area.y + area.height - 1 }} />
          <div className="screenshot-overlay__guide screenshot-overlay__guide--v" style={{ left: area.x }} />
          <div className="screenshot-overlay__guide screenshot-overlay__guide--v" style={{ left: area.x + area.width - 1 }} />
        </>
      )}
    </>
  );
}
