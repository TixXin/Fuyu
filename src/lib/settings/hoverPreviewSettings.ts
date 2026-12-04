export const HOVER_PREVIEW_SOURCES = [
  "agent",
  "music",
  "meeting",
  "todo",
  "unread",
  "timer",
  "clock",
] as const;

export type HoverPreviewSource = (typeof HOVER_PREVIEW_SOURCES)[number];

export const DEFAULT_HOVER_PREVIEW_SOURCES: readonly HoverPreviewSource[] = [
  "agent",
  "music",
  "meeting",
  "todo",
  "unread",
  "timer",
];

export const HOVER_PREVIEW_EMPTY_ACTIONS = ["summary", "clock", "hide"] as const;
export type HoverPreviewEmptyAction = (typeof HOVER_PREVIEW_EMPTY_ACTIONS)[number];

export const HOVER_PREVIEW_LAYOUTS = ["single", "dual"] as const;
export type HoverPreviewLayout = (typeof HOVER_PREVIEW_LAYOUTS)[number];

export type HoverPreviewSettingValues = {
  previewSources: HoverPreviewSource[];
  previewEmptyAction: HoverPreviewEmptyAction;
  previewLayout: HoverPreviewLayout;
  previewRotate: boolean;
  previewChipContext: boolean;
};

export const DEFAULT_HOVER_PREVIEW_SETTINGS: HoverPreviewSettingValues = {
  previewSources: [...DEFAULT_HOVER_PREVIEW_SOURCES],
  previewEmptyAction: "summary",
  previewLayout: "single",
  previewRotate: true,
  previewChipContext: true,
};

const SOURCE_SET = new Set<string>(HOVER_PREVIEW_SOURCES);

export function normalizeHoverPreviewSources(value: unknown): HoverPreviewSource[] {
  if (!Array.isArray(value)) return [...DEFAULT_HOVER_PREVIEW_SOURCES];
  const seen = new Set<HoverPreviewSource>();
  const result: HoverPreviewSource[] = [];
  for (const entry of value) {
    if (typeof entry !== "string" || !SOURCE_SET.has(entry)) continue;
    const source = entry as HoverPreviewSource;
    if (seen.has(source)) continue;
    seen.add(source);
    result.push(source);
  }
  return result;
}

export function normalizeHoverPreviewSettings(
  settings: Partial<Record<keyof HoverPreviewSettingValues, unknown>> | null | undefined,
): HoverPreviewSettingValues {
  const emptyAction = settings?.previewEmptyAction;
  const layout = settings?.previewLayout;
  return {
    previewSources: normalizeHoverPreviewSources(settings?.previewSources),
    previewEmptyAction:
      emptyAction === "summary" || emptyAction === "clock" || emptyAction === "hide"
        ? emptyAction
        : DEFAULT_HOVER_PREVIEW_SETTINGS.previewEmptyAction,
    previewLayout:
      layout === "single" || layout === "dual"
        ? layout
        : DEFAULT_HOVER_PREVIEW_SETTINGS.previewLayout,
    previewRotate: settings?.previewRotate !== false,
    previewChipContext: settings?.previewChipContext !== false,
  };
}
