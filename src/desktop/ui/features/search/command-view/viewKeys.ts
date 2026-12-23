import type { KeyboardEvent } from "react";
import type { CommandView, ViewAction } from "@fuyu/plugin-services";
import { DEFAULT_GRID_COLUMNS, matchesShortcut, primaryOf } from "./viewModel.ts";
import { isImeKey } from "../../../lib/imeKey.ts";

type Options = {
  view: CommandView | null;
  mac: boolean;
  actions: readonly ViewAction[];
  rowCount: number;
  selected: number;
  setSelected: (index: number) => void;
  openActions: () => void;
  back: () => void;
  run: (action: ViewAction) => void;
  submit: () => void;
};

export function viewKeyHandler({ view, mac, actions, rowCount, selected, setSelected, openActions, back, run, submit }: Options) {
  return (event: KeyboardEvent) => {
    if (isImeKey(event) || event.defaultPrevented) return;
    const mod = mac ? event.metaKey : event.ctrlKey;
    const key = event.key;
    if (mod && key.toLowerCase() === "k") {
      event.preventDefault();
      openActions();
      return;
    }
    if (key === "Escape") {
      event.preventDefault();
      back();
      return;
    }
    if (view?.type === "form" && mod && key === "Enter") {
      event.preventDefault();
      submit();
      return;
    }
    const shortcut = actions.find((action) => matchesShortcut(event, action.shortcut, mac));
    if (shortcut) {
      event.preventDefault();
      run(shortcut);
      return;
    }
    if (view?.type === "form" || mod || event.altKey) return;
    const columns = view?.type === "grid" ? (view.columns ?? DEFAULT_GRID_COLUMNS) : 1;
    const step = key === "ArrowDown" ? columns : key === "ArrowUp" ? -columns : view?.type === "grid" && key === "ArrowRight" ? 1 : view?.type === "grid" && key === "ArrowLeft" ? -1 : 0;
    if (step !== 0) {
      event.preventDefault();
      if (rowCount > 0) setSelected(Math.min(rowCount - 1, Math.max(0, selected + step)));
      return;
    }
    if (key === "Enter") {
      const primary = primaryOf(actions);
      if (!primary) return;
      event.preventDefault();
      run(primary);
    }
  };
}
