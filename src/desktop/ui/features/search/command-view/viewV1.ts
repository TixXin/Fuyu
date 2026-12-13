import type { CommandView, CommandViewPatch, ViewAction as LegacyViewAction } from "@fuyu/plugin-services";
import {
  VIEW_PROTOCOL_VERSION,
  adaptViewForSurface,
  fromCommandView,
  resolveViewText,
  toCommandView,
  type LegacyCommandView,
  type ViewAction,
  type ViewActionDispatch,
  type ViewBlock,
  type ViewDocument,
} from "@fuyu/plugin-view";
import { mergeViewPatch, type ViewLocale } from "./viewModel.ts";

export type QuickPanelView = CommandView | ViewDocument;

export function isViewDocument(value: unknown): value is ViewDocument {
  return (
    value !== null &&
    typeof value === "object" &&
    !Array.isArray(value) &&
    (value as { protocol?: unknown }).protocol === VIEW_PROTOCOL_VERSION &&
    typeof (value as { block?: unknown }).block === "object" &&
    (value as { block?: unknown }).block !== null
  );
}

export function normalizeQuickPanelDocument(raw: QuickPanelView | null, locale: ViewLocale): ViewDocument | null {
  if (!raw) return null;
  if (isViewDocument(raw)) {
    return adaptViewForSurface(raw, "command-palette", { locale }).view;
  }
  return fromCommandView(raw as unknown as LegacyCommandView);
}

function collectDispatches(block: ViewBlock, out: Map<string, ViewActionDispatch>) {
  if (block.type === "metric" || block.type === "detail" || block.type === "form") {
    for (const action of block.actions ?? []) out.set(action.id, action.dispatch);
    return;
  }
  if (block.type === "controls") {
    for (const item of block.items) out.set(item.action.id, item.action.dispatch);
    return;
  }
  if (block.type === "list") {
    const items = block.items ?? block.sections?.flatMap((section) => section.items) ?? [];
    for (const item of items) {
      for (const action of item.actions ?? []) out.set(action.id, action.dispatch);
    }
    return;
  }
  if (block.type === "grid") {
    const items = block.items ?? block.sections?.flatMap((section) => section.items) ?? [];
    for (const item of items) {
      for (const action of item.actions ?? []) out.set(action.id, action.dispatch);
    }
    return;
  }
  if (block.type === "stack") {
    for (const child of block.children) collectDispatches(child, out);
  }
}

export function actionDispatchesOf(doc: ViewDocument | null): Map<string, ViewActionDispatch> {
  const out = new Map<string, ViewActionDispatch>();
  if (!doc) return out;
  for (const action of doc.actions ?? []) out.set(action.id, action.dispatch);
  collectDispatches(doc.block, out);
  return out;
}

export function asLegacyCommandView(raw: QuickPanelView | null, locale: ViewLocale): CommandView | null {
  if (!raw) return null;
  if (!isViewDocument(raw)) return raw;
  const adapted = adaptViewForSurface(raw, "command-palette", { locale }).view;
  if (
    adapted.block.type === "list" ||
    adapted.block.type === "grid" ||
    adapted.block.type === "detail" ||
    adapted.block.type === "form"
  ) {
    return toCommandView(adapted, { locale }).view as unknown as CommandView;
  }
  return null;
}

export function isRichBlockDocument(raw: QuickPanelView | null): raw is ViewDocument {
  if (!isViewDocument(raw)) return false;
  return raw.block.type === "metric" || raw.block.type === "controls" || raw.block.type === "stack";
}

export function viewTitleOf(raw: QuickPanelView | null, locale: ViewLocale): string {
  if (!raw) return "";
  if (isViewDocument(raw)) return resolveViewText(raw.title, locale);
  return resolveViewText(raw.navigationTitle as unknown as string | Record<string, string> | undefined, locale);
}

export function documentActionsOf(doc: ViewDocument | null): LegacyViewAction[] {
  if (!doc) return [];
  const blockActions: readonly ViewAction[] =
    doc.block.type === "metric" || doc.block.type === "detail" || doc.block.type === "form"
      ? (doc.block.actions ?? [])
      : doc.block.type === "controls"
        ? doc.block.items.map((item) => item.action)
        : [];
  const combined = [...blockActions, ...(doc.actions ?? [])];
  const seen = new Set<string>();
  const out: LegacyViewAction[] = [];
  for (const action of combined) {
    if (seen.has(action.id)) continue;
    seen.add(action.id);
    out.push({
      id: action.id,
      title: action.title as LegacyViewAction["title"],
      ...(action.primary ? { primary: true } : {}),
      ...(action.destructive || action.tone === "danger" ? { style: "destructive" as const } : {}),
      ...(action.shortcut ? { shortcut: action.shortcut } : {}),
      ...(action.confirm ? { confirm: { title: action.confirm.title as LegacyViewAction["title"], ...(action.confirm.message ? { message: action.confirm.message as LegacyViewAction["title"] } : {}) } } : {}),
      ...(action.dispatch.kind === "copy" ? { copy: action.dispatch.text } : {}),
      ...(action.dispatch.kind === "openUrl" ? { openUrl: action.dispatch.url } : {}),
    });
  }
  return out;
}

export function mergeQuickPanelPatch(current: QuickPanelView, patch: CommandViewPatch | Record<string, unknown>): QuickPanelView {
  if (patch && typeof patch === "object" && "replace" in patch && patch.replace) {
    return patch.replace as QuickPanelView;
  }
  if (!isViewDocument(current)) {
    return mergeViewPatch(current, patch as CommandViewPatch);
  }
  const raw = patch as Record<string, unknown>;
  const { appendMarkdown, block: blockPatch, ...topFields } = raw;
  let nextBlock = current.block;
  if (blockPatch && typeof blockPatch === "object" && !Array.isArray(blockPatch)) {
    nextBlock = { ...current.block, ...(blockPatch as Record<string, unknown>), type: current.block.type } as ViewBlock;
  }
  if (typeof appendMarkdown === "string" && nextBlock.type === "detail") {
    nextBlock = { ...nextBlock, markdown: `${nextBlock.markdown ?? ""}${appendMarkdown}` };
  }
  return { ...current, ...topFields, protocol: VIEW_PROTOCOL_VERSION, block: nextBlock } as ViewDocument;
}
