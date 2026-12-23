import { useCallback, useEffect, useMemo, useRef, useState, type ComponentType, type KeyboardEvent } from "react";
import { FileText, Languages, Lightbulb, MessageCircleQuestion, PenLine, Search, SquareCheck, Wand } from "lucide-react";
import { askV1, searchV1, textActionsV1, todosV1, type TextActionInfo } from "@fuyu/plugin-services";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import type { BuiltinPlugin } from "../plugin-kernel/api.ts";
import { isBuiltinEnabled, subscribeBuiltinPlugins } from "../plugin-kernel/builtinSwitches";
import { windowServices } from "../plugin-kernel/services";
import { builtInActions, isAiAction, isCut, MAX_SENT_TEXT, searchQueryOf, todoOf, type BuiltInActionId } from "./actions.ts";
import { ActionResultView } from "./ActionResultView";
import { useTextActionRun } from "./useTextActionRun.ts";
import "../../components/list/IslandList.css";
import "./TextActionsPanel.css";

const NOTE_MS = 2600;
const MAX_KEYED = 9;
const todos = windowServices.get(todosV1);
const search = windowServices.get(searchV1);
const ask = windowServices.get(askV1);
const textActions = windowServices.get(textActionsV1);

type Icon = ComponentType<{ size?: number; strokeWidth?: number; absoluteStrokeWidth?: boolean; "aria-hidden"?: boolean | "true" }>;

const ICONS: Record<BuiltInActionId, Icon> = {
  translate: Languages,
  explain: Lightbulb,
  summarize: FileText,
  rewrite: PenLine,
  todo: SquareCheck,
  search: Search,
  ask: MessageCircleQuestion,
};

type Item = { key: string; label: string; note: string | null; Icon: Icon; run: () => void };

type TextActionsPanelProps = {
  visible: boolean;
  openedAt: number;
  isUnsaved?: boolean;
  text: string;
  openTranslationSettings: () => void;
};

const isOff = (error: unknown) => (error as { code?: unknown } | null)?.code === "not-ready";

function useBuiltinPlugins() {
  const [plugins, setPlugins] = useState<readonly BuiltinPlugin[] | null>(null);
  useEffect(() => subscribeBuiltinPlugins(setPlugins), []);
  return plugins;
}

export function TextActionsPanel({ visible, openedAt, text, isUnsaved = false, openTranslationSettings }: TextActionsPanelProps) {
  const t = useTranslation().ai;
  const errorText = useErrorText();
  const { locale: appLocale } = useLocale();
  const locale = appLocale === "en" ? "en" : "zh";
  const plugins = useBuiltinPlugins();
  const selected = text.trim();
  const active = visible && selected !== "";
  const { result, readiness, translate, askAi, runPlugin, clear } = useTextActionRun(active, openedAt);
  const [pluginActions, setPluginActions] = useState<readonly TextActionInfo[]>([]);
  const [note, setNote] = useState<string | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const noteTimer = useRef(0);

  const flash = useCallback((message: string) => {
    window.clearTimeout(noteTimer.current);
    setNote(message);
    noteTimer.current = window.setTimeout(() => setNote(null), NOTE_MS);
  }, []);
  useEffect(() => () => window.clearTimeout(noteTimer.current), []);

  useEffect(() => {
    setNote(null);
    if (!active) {
      setPluginActions([]);
      return;
    }
    let live = true;
    textActions.actions({ text: selected, locale }).then(
      (answer) => { if (live) setPluginActions(answer.actions); },
      () => { if (live) setPluginActions([]); },
    );
    return () => { live = false; };
  }, [active, openedAt, selected, locale]);

  useEffect(() => {
    if (!visible) return;
    rootRef.current?.focus();
    const frame = window.requestAnimationFrame(() => rootRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [visible, openedAt]);

  const copy = useCallback((value: string) => {
    void navigator.clipboard.writeText(value).then(() => flash(t.actions.copied), (error: unknown) => flash(errorText(error)));
  }, [errorText, flash, t.actions.copied]);

  const runBuiltIn = useCallback((id: BuiltInActionId) => {
    if (id === "translate") return translate(selected);
    if (isAiAction(id)) return askAi(id, selected, locale);
    if (id === "todo") {
      const todo = todoOf(selected);
      if (!todo) return;
      clear();
      todos.add(todo).then(() => flash(t.actions.savedTodo), (error: unknown) => flash(isOff(error) ? t.actions.todosOff : errorText(error)));
      return;
    }
    if (id === "search") {
      search.open({ query: searchQueryOf(selected) }).catch((error: unknown) => flash(errorText(error)));
      return;
    }
    ask.open({ text: selected }).catch((error: unknown) => flash(errorText(error)));
  }, [askAi, clear, errorText, flash, locale, selected, t.actions, translate]);

  const status = readiness && "ready" in readiness ? readiness : null;
  const failure = readiness && "failure" in readiness ? readiness.failure : null;
  const items = useMemo<Item[]>(() => {
    const builtIns = builtInActions({
      translate: readiness !== null && failure?.kind !== "off",
      ai: status?.ready === true,
      todo: isBuiltinEnabled(plugins, "todos"),
      search: isBuiltinEnabled(plugins, "search"),
      ask: isBuiltinEnabled(plugins, "ask", false),
    });
    return [
      ...builtIns.map((id) => ({ key: id, label: t.actions[id], note: null, Icon: ICONS[id], run: () => runBuiltIn(id) })),
      ...pluginActions.map((action) => ({
        key: `plugin:${action.id}`,
        label: action.label,
        note: action.note,
        Icon: Wand,
        run: () => runPlugin(action.id, selected, locale, () => flash(t.actions.done)),
      })),
    ];
  }, [failure?.kind, flash, locale, pluginActions, plugins, readiness, runBuiltIn, runPlugin, selected, status?.ready, t.actions]);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const index = Number(event.key) - 1;
    if (Number.isInteger(index) && index >= 0 && index < Math.min(items.length, MAX_KEYED)) {
      event.preventDefault();
      if (!event.repeat) items[index].run();
      return;
    }
    if (event.key === "Escape" && result) {
      event.preventDefault();
      clear();
    }
  };

  const resultLabel = result ? items.find((item) => item.key === result.action)?.label ?? t.actions.result : "";
  const setupHint = status?.ready === false || failure?.kind === "notConfigured";

  return (
    <div ref={rootRef} className="island-list-page text-actions" tabIndex={-1} onKeyDown={onKeyDown} aria-label={t.actions.title}>
      {selected ? (
        <blockquote className="text-actions__quote" aria-label={t.actions.selected} title={selected.slice(0, 600)}>{selected}</blockquote>
      ) : (
        <p className="text-actions__empty" role="status">{isUnsaved ? t.actions.selectionUnsaved : t.actions.nothingSelected}</p>
      )}
      {selected && (
        <div className="text-actions__bar" role="toolbar" aria-label={t.actions.actionsLabel}>
          {items.map((item, index) => (
            <button
              key={item.key}
              type="button"
              className="text-actions__action"
              data-action={item.key}
              aria-pressed={result?.action === item.key}
              title={item.note ?? undefined}
              onClick={item.run}
            >
              <item.Icon size={13} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
              <span>{item.label}</span>
              {index < MAX_KEYED && <kbd className="text-actions__key">{index + 1}</kbd>}
            </button>
          ))}
        </div>
      )}
      {selected && setupHint && !result && (
        <div className="text-actions__setup">
          <span>{t.actions.setupHint}</span>
          <button type="button" className="text-actions__link" onClick={openTranslationSettings}>{t.ask.openSettings}</button>
        </div>
      )}
      {result && <ActionResultView result={result} label={resultLabel} copy={copy} openTranslationSettings={openTranslationSettings} />}
      <p className="text-actions__status" role="status" aria-live="polite">{note ?? (result?.state === "done" && isCut(result.action, selected) ? t.actions.cut(MAX_SENT_TEXT) : "")}</p>
      <p className="text-actions__hint">{t.actions.hint}</p>
    </div>
  );
}
