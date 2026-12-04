import { ArrowDown, ArrowUp, Check } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { HOVER_PREVIEW_SOURCES } from "../../../lib/settings/hoverPreviewSettings";
import type {
  HoverPreviewEmptyAction,
  HoverPreviewLayout,
  HoverPreviewSource,
  IslandSettings,
} from "../../../lib/settings/types";
import "./HoverPreviewSettings.css";

function orderedPreviewSources(enabled: readonly HoverPreviewSource[]): HoverPreviewSource[] {
  const active = enabled.filter((item) => HOVER_PREVIEW_SOURCES.includes(item));
  const inactive = HOVER_PREVIEW_SOURCES.filter((item) => !active.includes(item));
  return [...active, ...inactive];
}

export function HoverPreviewSettings({
  settings,
  onChange,
}: {
  settings: IslandSettings;
  onChange: (patch: Partial<IslandSettings>) => void;
}) {
  const t = useTranslation();
  const expand = t.settings.expand;
  const layout = t.settings.layout;
  const enabledSet = new Set(settings.previewSources);
  const allSources = orderedPreviewSources(settings.previewSources);

  const toggleSource = (source: HoverPreviewSource) => {
    const next = enabledSet.has(source)
      ? settings.previewSources.filter((item) => item !== source)
      : [...settings.previewSources, source];
    onChange({ previewSources: next });
  };

  const moveSource = (source: HoverPreviewSource, delta: -1 | 1) => {
    const index = settings.previewSources.indexOf(source);
    const target = index + delta;
    if (index < 0 || target < 0 || target >= settings.previewSources.length) return;
    const next = [...settings.previewSources];
    [next[index], next[target]] = [next[target], next[index]];
    onChange({ previewSources: next });
  };

  return (
    <>
      <SettingsRow
        indent
        title={expand.previewSources}
        description={expand.previewSourcesHint}
      >
        <div className="hover-preview-sources" role="list" aria-label={expand.previewSources}>
          {allSources.map((source) => {
            const active = enabledSet.has(source);
            const activeIndex = active ? settings.previewSources.indexOf(source) : -1;
            const canMoveUp = active && activeIndex > 0;
            const canMoveDown = active && activeIndex < settings.previewSources.length - 1;
            return (
              <div
                key={source}
                role="listitem"
                className={`hover-preview-source${active ? " hover-preview-source--active" : ""}`}
              >
                <button
                  type="button"
                  role="switch"
                  aria-checked={active}
                  className="hover-preview-source__toggle"
                  onClick={() => toggleSource(source)}
                >
                  <span className="hover-preview-source__check" aria-hidden="true">
                    {active && <Check size={11} strokeWidth={2.5} />}
                  </span>
                  <span className="hover-preview-source__label">{expand.previewSourceNames[source]}</span>
                </button>
                {active && (
                  <span className="hover-preview-source__order">
                    <button
                      type="button"
                      className="hover-preview-source__move"
                      aria-label={`${expand.previewSourceNames[source]} · ${expand.previewMoveUp}`}
                      disabled={!canMoveUp}
                      onClick={() => moveSource(source, -1)}
                    >
                      <ArrowUp size={12} strokeWidth={2} />
                    </button>
                    <button
                      type="button"
                      className="hover-preview-source__move"
                      aria-label={`${expand.previewSourceNames[source]} · ${expand.previewMoveDown}`}
                      disabled={!canMoveDown}
                      onClick={() => moveSource(source, 1)}
                    >
                      <ArrowDown size={12} strokeWidth={2} />
                    </button>
                  </span>
                )}
              </div>
            );
          })}
        </div>
      </SettingsRow>
      <SettingsRow
        indent
        title={expand.previewEmptyAction}
        description={expand.previewEmptyActionHint}
        control={
          <SettingsChoice<HoverPreviewEmptyAction>
            value={settings.previewEmptyAction}
            ariaLabel={expand.previewEmptyAction}
            options={[
              { value: "summary", label: expand.previewEmptyActions.summary },
              { value: "clock", label: expand.previewEmptyActions.clock },
              { value: "hide", label: expand.previewEmptyActions.hide },
            ]}
            onChange={(previewEmptyAction) => onChange({ previewEmptyAction })}
          />
        }
      />
      <SettingsRow
        indent
        title={expand.previewLayout}
        description={expand.previewLayoutHint}
        control={
          <SettingsChoice<HoverPreviewLayout>
            value={settings.previewLayout}
            ariaLabel={expand.previewLayout}
            options={[
              { value: "single", label: expand.previewLayouts.single },
              { value: "dual", label: expand.previewLayouts.dual },
            ]}
            onChange={(previewLayout) => onChange({ previewLayout })}
          />
        }
      />
      <SettingsToggleRow
        indent
        title={expand.previewChipContext}
        description={expand.previewChipContextHint}
        checked={settings.previewChipContext}
        onChange={(previewChipContext) => onChange({ previewChipContext })}
      />
      {settings.previewLayout === "single" && (
        <SettingsToggleRow
          indent
          title={expand.previewRotate}
          description={expand.previewRotateHint}
          checked={settings.previewRotate}
          onChange={(previewRotate) => onChange({ previewRotate })}
        />
      )}
      <SettingsRow
        indent
        title={expand.previewAutoExpand}
        description={expand.previewAutoExpandHint}
        control={
          <SettingsChoice<string>
            value={String(settings.previewAutoExpandMs)}
            ariaLabel={expand.previewAutoExpand}
            options={[
              { value: "0", label: expand.previewAutoExpandOff },
              { value: "1000", label: layout.seconds(1) },
              { value: "1500", label: layout.seconds(1.5) },
              { value: "2500", label: layout.seconds(2.5) },
            ]}
            onChange={(value) => onChange({ previewAutoExpandMs: Number(value) })}
          />
        }
      />
    </>
  );
}
