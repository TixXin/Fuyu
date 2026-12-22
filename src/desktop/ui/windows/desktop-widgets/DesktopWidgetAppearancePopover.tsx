import { useRef } from "react";
import { FolderOpen, Image as ImageIcon, Trash2, X } from "lucide-react";
import { pickDesktopWidgetMedia } from "./api";
import {
  allowedDesktopMaterials,
  extractConfigSchemaFields,
  resolveEffectiveDesktopMaterial,
} from "./configSchemaFields";
import {
  allowedStylePresets, cardOpacity, matchStylePreset, materialPatch, rememberOwnLook, stylePresetPatch, type OwnLook,
} from "../../features/desktop-widgets/stylePresets";
import { DesktopWidgetConfigFields } from "./DesktopWidgetConfigFields";
import type {
  DesktopWidgetAppearance,
  DesktopWidgetImageFit,
  DesktopWidgetImageOrder,
  DesktopWidgetItem,
  DesktopWidgetMaterial,
  DesktopWidgetStylePreset,
} from "../../features/desktop-widgets/types";
import { useTranslation } from "../../i18n";

const FITS: readonly DesktopWidgetImageFit[] = ["cover", "contain", "fill"];
const INTERVALS = [30, 60, 300, 1800, 3600] as const;
const ORDERS: readonly DesktopWidgetImageOrder[] = ["sequential", "shuffle"];

type PopoverProps = {
  item: DesktopWidgetItem;
  globalOpacity: number;
  defaultMaterial?: DesktopWidgetMaterial;
  chromeLocked?: boolean;
  allowCustomBackdrop?: boolean;
  configSchema?: Record<string, unknown>;
  onPatchAppearance: (patch: Partial<DesktopWidgetAppearance>) => void;
  onPatchConfig: (patch: Record<string, unknown>) => void;
  onClose: () => void;
};

export function hasDesktopWidgetConfigSchema(schema?: Record<string, unknown>): boolean {
  return extractConfigSchemaFields(schema).length > 0;
}

export function DesktopWidgetAppearancePopover({
  item,
  globalOpacity,
  defaultMaterial = "solid",
  chromeLocked = false,
  allowCustomBackdrop = true,
  configSchema,
  onPatchAppearance,
  onPatchConfig,
  onClose,
}: PopoverProps) {
  const text = useTranslation().desktopWidgets.appearance;
  const materials = allowedDesktopMaterials(allowCustomBackdrop);
  const material = resolveEffectiveDesktopMaterial({
    itemMaterial: item.appearance?.material,
    defaultMaterial,
    chromeLocked,
    allowCustomBackdrop,
  });
  const presets = allowedStylePresets(materials);
  const preset = matchStylePreset(item.appearance?.preset, material);
  const opacity = cardOpacity(item.appearance, material, globalOpacity);
  const blur = item.appearance?.blur ?? 24;
  const image = item.appearance?.image ?? null;
  const configFields = extractConfigSchemaFields(configSchema);

  const ownLook = useRef<OwnLook | null>(null);
  const applyPreset = (id: DesktopWidgetStylePreset) => {
    ownLook.current = rememberOwnLook(ownLook.current, item.appearance, material);
    onPatchAppearance(stylePresetPatch(id));
  };
  const tune = (patch: Partial<DesktopWidgetAppearance>) => {
    if (preset) return onPatchAppearance(patch);
    ownLook.current = null;
    onPatchAppearance({ preset: undefined, ...patch });
  };

  const pickMedia = async (mode: "file" | "folder") => {
    if (!allowCustomBackdrop) return;
    try {
      const picked = await pickDesktopWidgetMedia(mode);
      if (!picked) return;
      onPatchAppearance({
        ...materialPatch(item.appearance, "image"),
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
          <span className="desktop-widget-popover__label">{text.presetLabel}</span>
          <div className="desktop-widget-popover__seg" role="group" aria-label={text.presetLabel}>
            {presets.map((id) => (
              <button
                key={id}
                type="button"
                className="desktop-widget-popover__chip desktop-widget-popover__chip--preset"
                data-preset={id}
                aria-pressed={preset === id}
                onClick={() => applyPreset(id)}
              >
                {text.presets[id]}
              </button>
            ))}
          </div>
        </div>
      )}
      {!chromeLocked && (
        <div className="desktop-widget-popover__section">
          <span className="desktop-widget-popover__label">{text.materialLabel}</span>
          <div className="desktop-widget-popover__seg">
            {materials.map((id) => (
              <button
                key={id}
                type="button"
                className="desktop-widget-popover__chip"
                data-material={id}
                aria-pressed={!preset && material === id}
                onClick={() => onPatchAppearance(materialPatch(item.appearance, id, ownLook.current))}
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
            onChange={(event) => tune({ opacity: Number(event.target.value) })}
          />
        </label>
      )}
      {!chromeLocked && allowCustomBackdrop && material === "liquid-glass" && (
        <label className="desktop-widget-popover__slider">
          <span>{text.blurLabel} · {blur}px</span>
          <input
            type="range"
            aria-label={text.blurLabel}
            min={4}
            max={48}
            step={2}
            value={blur}
            onChange={(event) => tune({ blur: Number(event.target.value) })}
          />
        </label>
      )}
      {!chromeLocked && allowCustomBackdrop && material === "image" && (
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
      <DesktopWidgetConfigFields
        fields={configFields}
        config={item.config}
        heading={text.configHeading}
        onPatchConfig={onPatchConfig}
      />
    </div>
  );
}
