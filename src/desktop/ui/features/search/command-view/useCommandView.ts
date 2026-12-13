import { useCallback, useEffect, useRef, useState } from "react";
import { COMMAND_VIEW_LIMITS, commandsV1, type CommandActionResult, type Json, type TypedPayload, type ViewText } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";
import { type FormValue, type ViewLocale } from "./viewModel.ts";
import { mergeQuickPanelPatch, type QuickPanelView } from "./viewV1.ts";

export type ViewTarget = { plugin: string; command: string; args?: Json; query?: string };

export type ViewLevel = {
  key: number;
  plugin: string;
  command: string;
  args?: Json;
  viewId: string | null;
  view: QuickPanelView | null;
  query: string;
  loading: boolean;
  error: unknown;
};

export type ViewItemRef = { id: string; section: string | null } | null;

type Options = {
  locale: ViewLocale;
  onExit: () => void;
  onClose: () => void;
  onCopy: (text: string) => void;
  onPage: (plugin: string, page: string) => void;
  onMessage: (message: ViewText | null) => void;
  tooDeep: string;
};

const commands = windowServices.get(commandsV1);

export function useCommandView({ locale, onExit, onClose, onCopy, onPage, onMessage, tooDeep }: Options) {
  const [levels, setLevels] = useState<ViewLevel[]>([]);
  const [pendingHandoff, setPendingHandoff] = useState<TypedPayload | null>(null);
  const latest = useRef<ViewLevel[]>([]);
  const nextKey = useRef(0);
  const seq = useRef(new Map<number, number>());
  latest.current = levels;

  const patchLevel = useCallback((key: number, patch: Partial<ViewLevel>) => {
    setLevels((current) => current.map((level) => (level.key === key ? { ...level, ...patch } : level)));
  }, []);

  const load = useCallback(
    async (level: ViewLevel, query: string) => {
      const mine = (seq.current.get(level.key) ?? 0) + 1;
      seq.current.set(level.key, mine);
      patchLevel(level.key, { loading: true, error: null });
      const viewId = latest.current.find((item) => item.key === level.key)?.viewId ?? level.viewId;
      try {
        const answer = await commands.view({ plugin: level.plugin, command: level.command, query, locale, ...(level.args === undefined ? {} : { args: level.args }), ...(viewId ? { viewId } : {}) });
        if (seq.current.get(level.key) !== mine) return;
        if (!latest.current.some((item) => item.key === level.key)) {
          void commands.closeView({ viewId: answer.viewId }).catch(() => undefined);
          return;
        }
        patchLevel(level.key, { viewId: answer.viewId, view: answer.view as QuickPanelView, loading: false });
      } catch (error) {
        if (seq.current.get(level.key) === mine) patchLevel(level.key, { loading: false, error });
      }
    },
    [locale, patchLevel],
  );

  const push = useCallback(
    (level: Omit<ViewLevel, "key">): ViewLevel | null => {
      if (latest.current.length >= COMMAND_VIEW_LIMITS.depth) {
        onMessage(tooDeep);
        return null;
      }
      const made = { ...level, key: ++nextKey.current };
      latest.current = [...latest.current, made];
      setLevels(latest.current);
      return made;
    },
    [onMessage, tooDeep],
  );

  const open = useCallback(
    (target: ViewTarget) => {
      const query = target.query ?? "";
      const level = push({ plugin: target.plugin, command: target.command, args: target.args, viewId: null, view: null, query, loading: true, error: null });
      if (level) void load(level, query);
    },
    [load, push],
  );

  const pop = useCallback(
    (count = 1) => {
      const keep = Math.max(0, latest.current.length - count);
      for (const level of latest.current.slice(keep)) if (level.viewId) void commands.closeView({ viewId: level.viewId }).catch(() => undefined);
      latest.current = latest.current.slice(0, keep);
      setLevels(latest.current);
      if (keep === 0) onExit();
    },
    [onExit],
  );

  const apply = useCallback(
    (level: ViewLevel, result: CommandActionResult & { push?: { viewId?: string } }) => {
      if (result.push && "command" in result.push) open({ plugin: result.push.plugin ?? level.plugin, command: result.push.command, args: result.push.args });
      else if (result.push && "view" in result.push) {
        push({ plugin: level.plugin, command: level.command, args: level.args, viewId: result.push.viewId ?? null, view: result.push.view as QuickPanelView, query: "", loading: false, error: null });
      }
      if (result.handoff?.payload) setPendingHandoff(result.handoff.payload);
      if (result.pop) pop(result.pop === true ? 1 : result.pop);
      if (result.replace) patchLevel(level.key, { view: result.replace as QuickPanelView });
      if (result.copy) onCopy(result.copy);
      if (result.page) onPage(level.plugin, result.page);
      if (result.message) onMessage(result.message);
      if (result.close) onClose();
    },
    [onClose, onCopy, onMessage, onPage, open, patchLevel, pop, push],
  );

  const act = useCallback(
    async (level: ViewLevel, action: string, item: ViewItemRef, values: Record<string, FormValue> = {}) => {
      if (!level.viewId) return;
      onMessage(null);
      try {
        const result = await commands.action({ plugin: level.plugin, command: level.command, viewId: level.viewId, action, item, values, query: level.query });
        apply(level, result ?? {});
      } catch (error) {
        patchLevel(level.key, { error });
      }
    },
    [apply, onMessage, patchLevel],
  );

  const runCommand = useCallback(
    async (plugin: string, command: string, args?: Json) => {
      onMessage(null);
      try {
        const result = await commands.run({ plugin, command, ...(args === undefined ? {} : { args }) });
        if (result && typeof result === "object") {
          const record = result as { copy?: string; page?: string; message?: ViewText; close?: boolean };
          if (record.copy) onCopy(record.copy);
          if (record.page) onPage(plugin, record.page);
          if (record.message) onMessage(record.message);
          if (record.close) onClose();
        }
      } catch (error) {
        onMessage(String(error instanceof Error ? error.message : error));
      }
    },
    [onClose, onCopy, onMessage, onPage],
  );

  const setQuery = useCallback((level: ViewLevel, query: string) => patchLevel(level.key, { query }), [patchLevel]);

  const reset = useCallback(() => {
    for (const level of latest.current) if (level.viewId) void commands.closeView({ viewId: level.viewId }).catch(() => undefined);
    latest.current = [];
    setLevels([]);
  }, []);

  useEffect(() => {
    const off = commands.on("viewUpdated", (event) => {
      setLevels((current) => current.map((level) => (level.viewId === event.viewId && level.view ? { ...level, view: mergeQuickPanelPatch(level.view, event.patch) } : level)));
    });
    return () => void off();
  }, []);

  useEffect(() => () => {
    for (const level of latest.current) if (level.viewId) void commands.closeView({ viewId: level.viewId }).catch(() => undefined);
  }, []);

  const clearHandoff = useCallback(() => setPendingHandoff(null), []);
  const startHandoff = useCallback((payload: TypedPayload) => setPendingHandoff(payload), []);

  return { levels, top: levels[levels.length - 1] ?? null, open, pop, act, runCommand, load, setQuery, reset, pendingHandoff, clearHandoff, startHandoff };
}
