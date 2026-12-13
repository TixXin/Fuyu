import { useEffect, useMemo, useState } from "react";
import { commandsV1, type CommandItem } from "@fuyu/plugin-services";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { useLocale, useTranslation } from "../../../i18n";
import {
  BUILTIN_GESTURE_ACTIONS,
  COLLAPSED_GESTURE_SLOTS,
  formatPluginGestureAction,
  parsePluginGestureAction,
  type CollapsedGestureBinding,
} from "../../../lib/collapsed-gestures/types";
import { useCollapsedGestures } from "../../../lib/collapsed-gestures/useCollapsedGestures";
import { windowServices } from "../services";
import { localizedTitle } from "../slotTitle";

const commandsClient = windowServices.get(commandsV1);

function useActiveCommands(): CommandItem[] {
  const [items, setItems] = useState<CommandItem[]>([]);
  useEffect(() => {
    let alive = true;
    const apply = (next: CommandItem[]) => {
      if (alive) setItems(next.filter((item) => item.active));
    };
    const refresh = () => void commandsClient.list().then((result) => apply(result.items)).catch(() => undefined);
    refresh();
    const offChanged = commandsClient.on("changed", (next) => apply(next.items));
    const offWatch = windowServices.watch(refresh);
    return () => {
      alive = false;
      void offChanged();
      offWatch();
    };
  }, []);
  return items;
}

export function CollapsedGesturesSection() {
  const text = useTranslation().settings.collapsedGestures;
  const { locale } = useLocale();
  const { bindings, setBinding } = useCollapsedGestures();
  const commands = useActiveCommands();

  const baseOptions = useMemo(() => {
    const builtins = BUILTIN_GESTURE_ACTIONS.map((value) => ({
      value: value as CollapsedGestureBinding,
      label: text.builtinActions[value],
    }));
    const pluginOptions = commands.map((item) => {
      const title = localizedTitle(item.title, locale) ?? item.id;
      return {
        value: formatPluginGestureAction(item.pluginId, item.id) as CollapsedGestureBinding,
        label: text.pluginCommandLabel(title, item.pluginId),
      };
    });
    return [...builtins, ...pluginOptions];
  }, [commands, locale, text]);

  const optionsFor = (current: CollapsedGestureBinding) => {
    if (baseOptions.some((option) => option.value === current)) return baseOptions;
    const parsed = parsePluginGestureAction(current);
    if (!parsed) return baseOptions;
    return [
      ...baseOptions,
      { value: current, label: text.missingPluginCommand(parsed.pluginId, parsed.commandId) },
    ];
  };

  return (
    <SettingsGroup title={text.title} hint={text.hint}>
      {COLLAPSED_GESTURE_SLOTS.map((slot) => (
        <SettingsRow
          key={slot}
          title={text.slots[slot]}
          control={
            <SettingsSelect<CollapsedGestureBinding>
              value={bindings[slot]}
              options={optionsFor(bindings[slot])}
              ariaLabel={text.slots[slot]}
              onChange={(next) => setBinding(slot, next)}
            />
          }
        />
      ))}
    </SettingsGroup>
  );
}
