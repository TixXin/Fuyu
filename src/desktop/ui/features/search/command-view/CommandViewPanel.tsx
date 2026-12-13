import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, RotateCw } from "lucide-react";
import { intentsV1, type IntentTarget, type Json, type TypedPayload, type ViewAction } from "@fuyu/plugin-services";
import type { ViewAction as UnifiedViewAction, ViewActionDispatch } from "@fuyu/plugin-view";
import { useErrorText, useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { windowServices } from "../../plugin-kernel/services";
import { openExternalUrl } from "../api.ts";
import { ViewActionPanel } from "./ViewActionPanel";
import { ViewBlocks } from "./ViewBlocks";
import { ViewConfirm } from "./ViewConfirm";
import { ViewDetailBody } from "./ViewDetailBody";
import { ViewForm } from "./ViewForm";
import { ViewGrid } from "./ViewGrid";
import { ViewList } from "./ViewList";
import type { useCommandView } from "./useCommandView.ts";
import { viewKeyHandler } from "./viewKeys.ts";
import { actionsOf, formValuesOf, groupsOf, hostFilters, inferItemPayload, isWebLink, missingField, primaryOf, rowsOf, textOf, type FormValue, type ViewLocale, type ViewRow } from "./viewModel.ts";
import { actionDispatchesOf, asLegacyCommandView, documentActionsOf, isRichBlockDocument, isViewDocument, normalizeQuickPanelDocument, viewTitleOf } from "./viewV1.ts";
import "./CommandView.css";

const intents = windowServices.get(intentsV1);

type Props = {
  stack: ReturnType<typeof useCommandView>;
  locale: ViewLocale;
  message: string | null;
  setMessage: (message: string | null) => void;
};

const MOD = isMacOS ? "⌘" : "Ctrl+";

export function CommandViewPanel({ stack, locale, message, setMessage }: Props) {
  const t = useTranslation().search;
  const errorText = useErrorText();
  const level = stack.top!;
  const rawView = level.view;
  const v1Doc = useMemo(() => (isViewDocument(rawView) ? normalizeQuickPanelDocument(rawView, locale) : null), [rawView, locale]);
  const view = useMemo(() => asLegacyCommandView(rawView, locale), [rawView, locale]);
  const richDoc = isRichBlockDocument(v1Doc) ? v1Doc : null;
  const dispatches = useMemo(() => actionDispatchesOf(v1Doc), [v1Doc]);
  const [selected, setSelected] = useState(0);
  const [panel, setPanel] = useState(false);
  const [sendToTargets, setSendToTargets] = useState<IntentTarget[]>([]);
  const [confirming, setConfirming] = useState<{ action: ViewAction; row: ViewRow | null } | null>(null);
  const [forms, setForms] = useState<Record<number, Record<string, FormValue>>>({});
  const [invalid, setInvalid] = useState<string | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const timer = useRef<number | undefined>(undefined);

  const groups = useMemo(() => (view && (view.type === "list" || view.type === "grid") ? groupsOf(view, level.query, locale) : []), [view, level.query, locale]);
  const rows = useMemo(() => rowsOf(groups), [groups]);
  const current = rows.length > 0 ? Math.min(selected, rows.length - 1) : -1;
  const row = current >= 0 ? rows[current] : null;
  const actions = view ? actionsOf(view, row) : documentActionsOf(v1Doc);
  const activePayload = useMemo(() => stack.pendingHandoff ?? inferItemPayload(view, row, locale), [stack.pendingHandoff, view, row, locale]);
  const values = view?.type === "form" ? (forms[level.key] ?? formValuesOf(view)) : {};
  const searchable = view?.type === "list" || view?.type === "grid";

  useEffect(() => {
    setSelected(0);
    setPanel(false);
    setSendToTargets([]);
    setConfirming(null);
    setInvalid(null);
    (inputRef.current ?? rootRef.current)?.focus();
  }, [level.key]);

  useEffect(() => {
    if (stack.pendingHandoff) setPanel(true);
  }, [stack.pendingHandoff]);

  useEffect(() => {
    if (!panel || !activePayload) {
      setSendToTargets([]);
      return;
    }
    let alive = true;
    void intents
      .find({ accepts: activePayload.type, excludePlugin: level.plugin })
      .then((res) => {
        if (alive) setSendToTargets(Array.isArray(res?.targets) ? res.targets : []);
      })
      .catch(() => {
        if (alive) setSendToTargets([]);
      });
    return () => {
      alive = false;
    };
  }, [panel, activePayload, level.plugin]);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  const runSendTo = (target: IntentTarget) => {
    setPanel(false);
    const payload = activePayload;
    stack.clearHandoff();
    if (!payload) return;
    void intents
      .dispatch({ plugin: target.plugin, command: target.command, payload })
      .then((res) => {
        if (res?.open) {
          stack.open({ plugin: res.open.plugin, command: res.open.command, args: res.open.args as unknown as Json });
        } else if (typeof res?.output === "string" && res.output.trim() !== "") {
          setMessage(res.output);
        } else {
          setMessage(t.view.sentTo(textOf(target.title, locale)));
        }
      })
      .catch((error) => setMessage(t.failed(errorText(error))));
    rootRef.current?.focus();
  };

  const executeDispatch = (dispatch: ViewActionDispatch, target: ViewRow | null, extraValues: Record<string, FormValue> = {}) => {
    if (dispatch.kind === "copy") {
      void navigator.clipboard.writeText(dispatch.text).then(() => setMessage(t.copied)).catch(() => undefined);
    } else if (dispatch.kind === "openUrl") {
      if (isWebLink(dispatch.url)) void openExternalUrl(dispatch.url).catch((error) => setMessage(t.failed(errorText(error))));
    } else if (dispatch.kind === "command") {
      void stack.runCommand(level.plugin, dispatch.command, dispatch.args as Json | undefined);
    } else if (dispatch.kind === "intent") {
      stack.startHandoff({ type: dispatch.payloadType as TypedPayload["type"], data: dispatch.data as Json });
    } else {
      void stack.act(level, dispatch.action, target ? { id: target.item.id, section: target.section } : null, { ...values, ...extraValues });
    }
  };

  const run = (action: ViewAction, target: ViewRow | null = row, confirmed = false) => {
    setPanel(false);
    stack.clearHandoff();
    if (action.confirm && !confirmed) {
      setConfirming({ action, row: target });
      return;
    }
    setConfirming(null);
    const dispatch = dispatches.get(action.id);
    if (dispatch) {
      executeDispatch(dispatch, target);
    } else if (action.copy !== undefined) {
      void navigator.clipboard.writeText(action.copy).then(() => setMessage(t.copied)).catch(() => undefined);
    } else if (action.openUrl !== undefined) {
      if (isWebLink(action.openUrl)) void openExternalUrl(action.openUrl).catch((error) => setMessage(t.failed(errorText(error))));
    } else {
      void stack.act(level, action.id, target ? { id: target.item.id, section: target.section } : null, values);
    }
    rootRef.current?.focus();
  };

  const runUnified = (action: UnifiedViewAction, extra?: { value?: string | number | boolean }) => {
    setPanel(false);
    stack.clearHandoff();
    if (action.confirm) {
      const legacyConfirm: ViewAction = {
        id: action.id,
        title: action.title as ViewAction["title"],
        confirm: {
          title: action.confirm.title as ViewAction["title"],
          ...(action.confirm.message ? { message: action.confirm.message as ViewAction["title"] } : {}),
        },
        ...(action.destructive ? { style: "destructive" } : {}),
      };
      setConfirming({ action: legacyConfirm, row: null });
      return;
    }
    executeDispatch(action.dispatch, null, extra?.value === undefined ? {} : { value: extra.value });
    rootRef.current?.focus();
  };

  const submit = () => {
    if (view?.type !== "form") return;
    const missing = missingField(view.fields, values);
    setInvalid(missing?.id ?? null);
    if (missing) {
      setMessage(t.view.required(textOf(missing.title, locale)));
      return;
    }
    void stack.act(level, view.submit.action ?? "submit", null, values);
  };

  const runRow = (index: number) => {
    setSelected(index);
    const primary = view ? primaryOf(actionsOf(view, rows[index] ?? null)) : null;
    if (primary) run(primary, rows[index]);
  };

  const changeQuery = (query: string) => {
    stack.setQuery(level, query);
    setSelected(0);
    setMessage(null);
    if (!view || view.type === "detail" || view.type === "form" || hostFilters(view)) return;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void stack.load(level, query), view.searchBar?.throttle ? 300 : 80);
  };

  const onKeyDown = viewKeyHandler({
    view,
    mac: isMacOS,
    actions,
    rowCount: rows.length,
    selected: Math.max(0, current),
    setSelected,
    openActions: () => setPanel(true),
    back: () => stack.pop(1),
    run: (action) => run(action),
    submit,
  });

  const title = viewTitleOf(rawView, locale);
  const empty = view && (view.type === "list" || view.type === "grid") && rows.length === 0 && !level.loading;
  const status = level.error ? t.view.failed(errorText(level.error)) : message ?? (level.loading && !rawView ? t.view.loading : empty ? (level.query && hostFilters(view) ? t.view.noMatch(level.query) : textOf(view.emptyView?.title, locale) || t.view.empty) : null);

  return (
    <div ref={rootRef} className="search-view" tabIndex={-1} onKeyDown={onKeyDown}>
      <div className="search-panel__bar search-view__bar">
        <button className="search-view__back" type="button" aria-label={t.view.back} title={t.view.back} onClick={() => stack.pop(1)}>
          <ArrowLeft size={14} strokeWidth={1.8} absoluteStrokeWidth aria-hidden="true" />
        </button>
        {searchable ? (
          <input
            ref={inputRef}
            className="search-panel__input"
            type="text"
            value={level.query}
            placeholder={textOf(view.searchBar?.placeholder, locale) || title || t.view.filter}
            aria-label={title || t.view.filter}
            aria-controls="search-view-items"
            aria-activedescendant={current >= 0 && view.type === "list" ? `search-view-item-${current}` : undefined}
            spellCheck={false}
            autoComplete="off"
            onChange={(event) => changeQuery(event.target.value)}
          />
        ) : (
          <span className="search-view__title">{title}</span>
        )}
        {view && (level.loading || view.isLoading) && <span className="search-view__loading" role="status">{t.view.loading}</span>}
      </div>
      {view?.type === "list" && <ViewList view={view} groups={groups} selected={current} plugin={level.plugin} locale={locale} onSelect={setSelected} onRun={runRow} />}
      {view?.type === "grid" && <ViewGrid view={view} groups={groups} selected={current} plugin={level.plugin} locale={locale} onSelect={setSelected} onRun={runRow} />}
      {view?.type === "detail" && (
        <div className="search-view__scroll">
          <ViewDetailBody markdown={view.markdown} metadata={view.metadata} plugin={level.plugin} locale={locale} />
        </div>
      )}
      {view?.type === "form" && (
        <div className="search-view__scroll">
          <ViewForm
            view={view}
            values={values}
            invalid={invalid}
            locale={locale}
            submitKey={`${MOD}${isMacOS ? "↩" : "Enter"}`}
            onChange={(id, value) => setForms((all) => ({ ...all, [level.key]: { ...values, [id]: value } }))}
            onSubmit={submit}
          />
        </div>
      )}
      {richDoc && (
        <div className="search-view__scroll">
          <ViewBlocks block={richDoc.block} locale={locale} onAction={runUnified} />
        </div>
      )}
      {status && (
        <p className={`search-panel__status${level.error ? " search-view__status--error" : message ? " search-panel__status--message" : ""}`} role="status">
          {status}
          {level.error ? (
            <button className="search-fallback__restore search-view__retry" type="button" onClick={() => void stack.load(level, level.query)}>
              <RotateCw size={11} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
              {t.view.retry}
            </button>
          ) : null}
        </p>
      )}
      <p className="search-panel__hint search-view__hint">
        <span className="search-view__hint-keys">{t.view.hint}</span>
        <span className="search-view__hint-actions">{t.view.actionsHint(`${MOD}K`)}</span>
      </p>
      {panel && (
        <ViewActionPanel
          actions={stack.pendingHandoff ? [] : actions}
          sendToTargets={sendToTargets}
          plugin={level.plugin}
          locale={locale}
          mac={isMacOS}
          onRun={(action) => run(action)}
          onSendTo={runSendTo}
          onClose={() => {
            setPanel(false);
            stack.clearHandoff();
            rootRef.current?.focus();
          }}
        />
      )}
      {confirming && <ViewConfirm action={confirming.action} locale={locale} onConfirm={() => run(confirming.action, confirming.row, true)} onCancel={() => { setConfirming(null); rootRef.current?.focus(); }} />}
    </div>
  );
}
