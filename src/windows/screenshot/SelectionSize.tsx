import { useState, type KeyboardEvent } from "react";
import { sizedRect, type PixelRect, type Size } from "../../features/screenshot/selection";
import { useTranslation } from "../../i18n";

type Props = { selection: PixelRect; bounds: Size | null; inside: boolean; onResize: (rect: PixelRect) => void };

export function SelectionSize({ selection, bounds, inside, onResize }: Props) {
  const t = useTranslation().screenshot;
  const [draft, setDraft] = useState<{ width: string; height: string } | null>(null);
  const className = `screenshot-overlay__size screenshot-overlay__size--edit${inside ? " screenshot-overlay__size--inside" : ""}`;
  if (!draft || !bounds) {
    return (
      <button
        type="button"
        className={className}
        title={t.sizeEdit}
        aria-label={t.sizeEdit}
        onPointerDown={(event) => event.stopPropagation()}
        onMouseDown={(event) => event.preventDefault()}
        onClick={() => setDraft({ width: String(selection.width), height: String(selection.height) })}
      >
        {selection.width} × {selection.height}
      </button>
    );
  }
  const apply = () => {
    const width = Number(draft.width);
    const height = Number(draft.height);
    if (Number.isFinite(width) && Number.isFinite(height) && width > 0 && height > 0) onResize(sizedRect(selection, width, height, bounds));
    setDraft(null);
  };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation();
    if (event.key === "Enter") apply();
    else if (event.key === "Escape") setDraft(null);
  };
  const field = (part: "width" | "height", label: string) => (
    <input
      className="screenshot-overlay__size-input"
      inputMode="numeric"
      aria-label={label}
      title={label}
      value={draft[part]}
      autoFocus={part === "width"}
      onChange={(event) => setDraft({ ...draft, [part]: event.target.value.replace(/\D/g, "").slice(0, 5) })}
      onKeyDown={onKeyDown}
      onFocus={(event) => event.target.select()}
    />
  );
  return (
    <span
      className={className}
      onPointerDown={(event) => event.stopPropagation()}
      onBlur={(event) => {
        if (!(event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget))) apply();
      }}
    >
      {field("width", t.sizeWidth)} × {field("height", t.sizeHeight)}
    </span>
  );
}
