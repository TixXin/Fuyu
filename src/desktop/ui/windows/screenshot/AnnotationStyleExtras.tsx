import { Baseline, PaintBucket, Pipette } from "lucide-react";
import { nextFill, type Annotation, type Fill } from "../../features/screenshot/annotations";
import { useTranslation } from "../../i18n";
import type { AnnotationSelect } from "./useAnnotationSelect";
import type { Annotations } from "./useAnnotations";

type Parts = { color: boolean; fill: boolean; box: boolean };

type Props = {
  annotations: Annotations;
  select: AnnotationSelect;
  parts: Parts;
  activeColor: string;
  prefix: "screenshot-overlay" | "pin-annotate";
  buttonClass: string;
  iconSize: number;
};

function fillOf(item: Annotation | null, fallback: Fill): Fill {
  if (!item) return fallback;
  return item.kind === "rect" || item.kind === "ellipse" ? item.fill ?? "none" : "none";
}

export function AnnotationStyleExtras({ annotations, select, parts, activeColor, prefix, buttonClass, iconSize }: Props) {
  const t = useTranslation().screenshot;
  const picked = select.selected;
  const fill = fillOf(picked, annotations.style.fill);
  const box = picked ? picked.kind === "text" && !!picked.box : annotations.style.box;
  const pickColor = (color: string) => {
    if (picked) select.restyle({ color });
    annotations.setColor(color);
  };
  const active = (on: boolean) => `${buttonClass}${on ? ` ${buttonClass}--active` : ""}`;
  return (
    <>
      {parts.color && annotations.style.recent.map((color) => (
        <button
          key={color}
          type="button"
          className={`${prefix}__swatch${activeColor === color ? ` ${prefix}__swatch--active` : ""}`}
          style={{ background: color }}
          aria-label={t.color(color)}
          aria-pressed={activeColor === color}
          title={color}
          onClick={() => pickColor(color)}
        />
      ))}
      {parts.color && (
        <label className={buttonClass} title={t.customColor} aria-label={t.customColor}>
          <Pipette size={iconSize} />
          <input type="color" className={`${prefix}__color-input`} value={activeColor.toLowerCase()} onChange={(event) => pickColor(event.target.value.toUpperCase())} />
        </label>
      )}
      {parts.fill && (
        <button type="button" className={active(fill !== "none")} aria-label={t.fill[fill]} aria-pressed={fill !== "none"} title={t.fill[fill]} onClick={() => (picked ? select.restyle({ fill: nextFill(fill) }) : annotations.setFill(nextFill(fill)))}>
          <PaintBucket size={iconSize} />
        </button>
      )}
      {parts.box && (
        <button type="button" className={active(box)} aria-label={t.textBox} aria-pressed={box} title={t.textBox} onClick={() => (picked ? select.restyle({ box: !box }) : annotations.setBox(!box))}>
          <Baseline size={iconSize} />
        </button>
      )}
    </>
  );
}
