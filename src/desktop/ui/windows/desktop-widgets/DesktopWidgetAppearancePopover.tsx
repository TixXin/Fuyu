import { FolderOpen, Image as ImageIcon, Trash2, X } from "lucide-react";
import { pickDesktopWidgetMedia } from "../../features/desktop-widgets/api";
import type {
  DesktopWidgetAppearance,
  DesktopWidgetImageFit,
  DesktopWidgetImageOrder,
  DesktopWidgetItem,
  DesktopWidgetMaterial,
} from "../../features/desktop-widgets/types";
import { useTranslation } from "../../i18n";

const MATERIALS: readonly DesktopWidgetMaterial[] = ["solid", "liquid-glass", "image", "frameless"];
const FITS: readonly DesktopWidgetImageFit[] = ["cover", "contain", "fill"];
const INTERVALS = [30, 60, 300, 1800, 3600] as const;
const ORDERS: readonly DesktopWidgetImageOrder[] = ["sequential", "shuffle"];

type ConfigProperty = {
  type?: string;
  title?: string;
  enum?: unknown[];
  default?: unknown;
};

type PopoverProps = {
  item: DesktopWidgetItem;
  globalOpacity: number;
  defaultMaterial?: DesktopWidgetMaterial;
  chromeLocked?: boolean;
  configSchema?: Record<string, unknown>;
  onPatchAppearance: (patch: Partial<DesktopWidgetAppearance>) => void;
  onPatchConfig: (patch: Record<string, unknown>) => void;
  onClose: () => void;
};

export function hasDesktopWidgetConfigSchema(schema?: Record<string, unknown>): boolean {
  return schemaProperties(schema).length > 0;
}

function schemaProperties(schema?: Record<string, unknown>): Array<[string, ConfigProperty]> {
  const props = schema?.properties;
  if (!props || typeof props !== "object" || Array.isArray(props)) return [];
  return Object.entries(props as Record<string, unknown>)
    .filter((entry): entry is [string, ConfigProperty] => Boolean(entry[1] && typeof entry[1] === "object"))
    .slice(0, 8);
}

export function DesktopWidgetAppearancePopover({
  item,
  globalOpacity,
  defaultMaterial = "solid",
  chromeLocked = false,
  configSchema,
  onPatchAppearance,
  onPatchConfig,
  onClose,
}: PopoverProps) {
  const text = useTranslation().desktopWidgets.appearance;
  const material: DesktopWidgetMaterial = chromeLocked ? "frameless" : (item.appearance?.material ?? defaultMaterial);
  const opacity = item.appearance?.opacity ?? globalOpacity;
  const blur = item.appearance?.blur ?? 24;
  const image = item.appearance?.image ?? null;
  const propsList = schemaProperties(configSchema);

  const pickMedia = async (mode: "file" | "folder") => {
    try {
      const picked = await pickDesktopWidgetMedia(mode);
      if (!picked) return;
      onPatchAppearance({
        material: "image",
        image: {
          grantId: picked.grantId,
          mode: picked.mode,
          label: picked.label,
          fit: image?.fit ?? "cover",
          intervalSec: image?.intervalSec ?? 300,
          order: image?.order ?? "sequential",
          scrim: image?.scrim ?? 28,
          blur: image?.blur ?? 0,
        },
      });
    } catch {
      return;
    }
  };

  return (
    <div
      className="desktop-widget-popover"
      role="dialog"
      aria-label={text.title}
      onClick={(event) => event.stopPropagation()}
      onPointerDown={(event) => event.stopPropagation()}
    >
      <div className="desktop-widget-popover__head">
        <span className="desktop-widget-popover__title">{text.title}</span>
        <button type="button" className="desktop-widget-card__btn" aria-label={text.close} onClick={onClose}>
          <X size={12} strokeWidth={2.3} aria-hidden="true" />
        </button>
      </div>
      {!chromeLocked && (
        <div className="desktop-widget-popover__section">
          <span className="desktop-widget-popover__label">{text.materialLabel}</span>
          <div className="desktop-widget-popover__seg">
            {MATERIALS.map((id) => (
              <button
                key={id}
                type="button"
                className="desktop-widget-popover__chip"
                data-material={id}
                aria-pressed={material === id}
                onClick={() => onPatchAppearance({ material: id })}
              >
                {text.materials[id]}
              </button>
            ))}
          </div>
        </div>
      )}
      {!chromeLocked && material !== "frameless" && (
        <label className="desktop-widget-popover__slider">
          <span>{text.opacityLabel} · {opacity}%</span>
          <input
            type="range"
            aria-label={text.opacityLabel}
            min={0}
            max={100}
            step={2}
            value={opacity}
            onChange={(event) => onPatchAppearance({ opacity: Number(event.target.value) })}
          />
        </label>
      )}
      {!chromeLocked && material === "liquid-glass" && (
        <label className="desktop-widget-popover__slider">
          <span>{text.blurLabel} · {blur}px</span>
          <input
            type="range"
            aria-label={text.blurLabel}
            min={4}
            max={48}
            step={2}
            value={blur}
            onChange={(event) => onPatchAppearance({ blur: Number(event.target.value) })}
          />
        </label>
      )}
      {!chromeLocked && material === "image" && (
        <div className="desktop-widget-popover__section">
          <div className="desktop-widget-popover__row">
            <button type="button" className="desktop-widget-popover__chip" onClick={() => void pickMedia("file")}>
              <ImageIcon size={11} strokeWidth={2.2} aria-hidden="true" />
              <span>{text.pickImage}</span>
            </button>
            <button type="button" className="desktop-widget-popover__chip" onClick={() => void pickMedia("folder")}>
              <FolderOpen size={11} strokeWidth={2.2} aria-hidden="true" />
              <span>{text.pickFolder}</span>
            </button>
            {image ? (
              <button
                type="button"
                className="desktop-widget-popover__chip"
                aria-label={text.clearImage}
                onClick={() => onPatchAppearance({ image: null })}
              >
                <Trash2 size={11} strokeWidth={2.2} aria-hidden="true" />
              </button>
            ) : null}
          </div>
          <span className="desktop-widget-popover__meta">
            {image ? text.imageSelected(image.label, image.mode === "folder" ? 2 : 1) : text.imageEmpty}
          </span>
          {image ? (
            <>
              <div className="desktop-widget-popover__seg">
                {FITS.map((fit) => (
                  <button
                    key={fit}
                    type="button"
                    className="desktop-widget-popover__chip"
                    aria-pressed={image.fit === fit}
                    onClick={() => onPatchAppearance({ image: { ...image, fit } })}
                  >
                    {text.fits[fit]}
                  </button>
                ))}
              </div>
              {image.mode === "folder" && (
                <>
                  <div className="desktop-widget-popover__seg">
                    {INTERVALS.map((sec) => (
                      <button
                        key={sec}
                        type="button"
                        className="desktop-widget-popover__chip"
                        aria-pressed={image.intervalSec === sec}
                        onClick={() => onPatchAppearance({ image: { ...image, intervalSec: sec } })}
                      >
                        {text.intervals[String(sec)] ?? `${sec}s`}
                      </button>
                    ))}
                  </div>
                  <div className="desktop-widget-popover__seg">
                    {ORDERS.map((order) => (
                      <button
                        key={order}
                        type="button"
                        className="desktop-widget-popover__chip"
                        aria-pressed={image.order === order}
                        onClick={() => onPatchAppearance({ image: { ...image, order } })}
                      >
                        {text.orders[order]}
                      </button>
                    ))}
                  </div>
                </>
              )}
              <label className="desktop-widget-popover__slider">
                <span>{text.scrimLabel} · {image.scrim}%</span>
                <input
                  type="range"
                  aria-label={text.scrimLabel}
                  min={0}
                  max={80}
                  step={4}
                  value={image.scrim}
                  onChange={(event) => onPatchAppearance({ image: { ...image, scrim: Number(event.target.value) } })}
                />
              </label>
              <label className="desktop-widget-popover__slider">
                <span>{text.blurLabel} · {image.blur}px</span>
                <input
                  type="range"
                  aria-label={text.blurLabel}
                  min={0}
                  max={24}
                  step={2}
                  value={image.blur}
                  onChange={(event) => onPatchAppearance({ image: { ...image, blur: Number(event.target.value) } })}
                />
              </label>
            </>
          ) : null}
        </div>
      )}
      {propsList.length > 0 && (
        <div className="desktop-widget-popover__section">
          <span className="desktop-widget-popover__label">{text.configHeading}</span>
          {propsList.map(([key, prop]) => {
            const current = item.config?.[key] ?? prop.default;
            if (prop.type === "boolean") {
              const checked = current === true;
              return (
                <button
                  key={key}
                  type="button"
                  className="desktop-widget-popover__chip"
                  aria-pressed={checked}
                  onClick={() => onPatchConfig({ [key]: !checked })}
                >
                  {prop.title ?? key}: {checked ? "ON" : "OFF"}
                </button>
              );
            }
            if (Array.isArray(prop.enum) && prop.enum.length > 0) {
              return (
                <div key={key} className="desktop-widget-popover__seg">
                  <span className="desktop-widget-popover__meta">{prop.title ?? key}</span>
                  {prop.enum.map((opt) => {
                    const str = String(opt);
                    return (
                      <button
                        key={str}
                        type="button"
                        className="desktop-widget-popover__chip"
                        aria-pressed={current === opt}
                        onClick={() => onPatchConfig({ [key]: opt })}
                      >
                        {str}
                      </button>
                    );
                  })}
                </div>
              );
            }
            return null;
          })}
        </div>
      )}
    </div>
  );
}
