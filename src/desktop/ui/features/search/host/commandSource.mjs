export const COMMANDS_SOURCE = "commands";
export const OWN_PLUGIN = "search";

const LABEL = Object.freeze({ "zh-CN": "插件命令", en: "Plugin commands" });

const pick = (map, locale) => {
  if (!map || typeof map !== "object") return "";
  const value = map[locale] ?? map["zh-CN"] ?? map.en ?? Object.values(map)[0];
  return typeof value === "string" ? value : "";
};

const others = (map, locale) =>
  map && typeof map === "object" ? Object.entries(map).filter(([key, value]) => key !== locale && typeof value === "string").map(([, value]) => value) : [];

export function commandItems(list, locale) {
  const items = [];
  for (const command of Array.isArray(list) ? list : []) {
    if (!command || command.pluginId === OWN_PLUGIN || command.active === false) continue;
    const title = pick(command.title, locale) || command.id;
    const plugin = pick(command.pluginName, locale) || command.pluginId;
    items.push({
      id: `${command.pluginId}#${command.id}`,
      title,
      subtitle: command.keybinding ? `${plugin} · ${command.keybinding}` : plugin,
      icon: "zap",
      keywords: [...others(command.title, locale), ...(Array.isArray(command.keywords) ? command.keywords.slice(0, 10) : []), plugin, ...others(command.pluginName, locale), command.id],
      command: { plugin: command.pluginId, command: command.id },
    });
  }
  return items;
}

export function commandSource(commands) {
  return {
    id: COMMANDS_SOURCE,
    label: LABEL,
    icon: "zap",
    order: 40,
    items: async ({ locale }) => commandItems((await commands.list())?.items, locale),
    run: async (item) => {
      await commands.run(item.command);
    },
  };
}
