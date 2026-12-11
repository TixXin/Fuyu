import { useCallback, useEffect, useRef } from "react";
import type { ViewText } from "@fuyu/plugin-services";
import { useTranslation } from "../../i18n";
import { commandKey, commandOfEntry } from "./commandTarget.ts";
import { useCommandView } from "./command-view/useCommandView.ts";
import { textOf, type ViewLocale } from "./command-view/viewModel.ts";
import type { FallbackItem } from "./fallbacks.ts";
import { openablePage } from "./islandPages.ts";
import type { SearchEntry } from "./match.ts";
import { commandsClient, useViewCommands } from "./useViewCommands.ts";

type Options = {
  visible: boolean;
  openedAt: number;
  locale: ViewLocale;
  collapse: () => void;
  openPage: (page: string) => void;
  setMessage: (message: string | null) => void;
  remember: (entry: Pick<SearchEntry, "source" | "id">) => void;
  resetSearch: () => void;
  onExit: () => void;
};

type CommandFallback = Extract<FallbackItem, { kind: "command" }>;

export function useSearchViews({ visible, openedAt, locale, collapse, openPage, setMessage, remember, resetSearch, onExit }: Options) {
  const t = useTranslation().search;
  const commands = useViewCommands(visible, locale);
  const resetStack = useRef<() => void>(() => undefined);

  const leave = useCallback(() => {
    resetStack.current();
    resetSearch();
  }, [resetSearch]);

  const stack = useCommandView({
    locale,
    tooDeep: t.view.tooDeep,
    onExit,
    onClose: useCallback(() => {
      leave();
      collapse();
    }, [collapse, leave]),
    onCopy: useCallback((text: string) => void navigator.clipboard.writeText(text).then(() => setMessage(t.copied)).catch(() => undefined), [setMessage, t.copied]),
    onPage: useCallback(
      (plugin: string, page: string) => {
        const target = openablePage(page, plugin);
        if (!target) return;
        leave();
        openPage(target);
      },
      [leave, openPage],
    ),
    onMessage: useCallback((message: ViewText | null) => setMessage(message === null ? null : textOf(message, locale)), [locale, setMessage]),
  });
  resetStack.current = stack.reset;

  useEffect(() => {
    resetStack.current();
  }, [visible, openedAt]);

  const openEntry = useCallback(
    (entry: Pick<SearchEntry, "source" | "id">): boolean => {
      const ref = commandOfEntry(entry);
      const command = ref ? commands.byKey.get(commandKey(ref)) : undefined;
      if (!ref || command?.mode !== "view") return false;
      remember(entry);
      setMessage(null);
      stack.open(ref);
      return true;
    },
    [commands.byKey, remember, setMessage, stack],
  );

  const runCommand = useCallback(
    async (item: CommandFallback, query: string) => {
      setMessage(null);
      if (item.view) {
        stack.open({ plugin: item.plugin, command: item.command, query, args: { query } });
        return;
      }
      await commandsClient.run({ plugin: item.plugin, command: item.command, args: { query } });
      resetSearch();
      collapse();
    },
    [collapse, resetSearch, setMessage, stack],
  );

  return { stack, fallbackItems: commands.fallbackItems, openEntry, runCommand };
}
