export const MARKET_SOURCE = "market";

const LABEL = Object.freeze({ "zh-CN": "插件市场", en: "Plugin market" });

const CATEGORIES = Object.freeze([
  { id: "productivity", zh: "效率", en: "Productivity" },
  { id: "utilities", zh: "工具", en: "Utilities" },
  { id: "todos", zh: "待办", en: "To-dos" },
  { id: "information", zh: "资讯", en: "News & info" },
  { id: "developer", zh: "开发", en: "Developer" },
  { id: "media", zh: "媒体", en: "Media" },
  { id: "ai", zh: "AI", en: "AI" },
  { id: "appearance", zh: "外观", en: "Look" },
  { id: "communication", zh: "沟通", en: "Communication" },
]);

const pick = (map, locale) => {
  if (typeof map === "string") return map.trim();
  if (!map || typeof map !== "object") return "";
  const value = map[locale] ?? map["zh-CN"] ?? map.en ?? Object.values(map)[0];
  return typeof value === "string" ? value.trim() : "";
};

const others = (map, locale) =>
  map && typeof map === "object"
    ? Object.entries(map)
        .filter(([key, value]) => key !== locale && typeof value === "string" && value.trim())
        .map(([, value]) => value.trim())
    : [];

export function marketItems(snapshot, locale) {
  const isZh = locale === "zh-CN";
  const plugins = Array.isArray(snapshot?.plugins) ? snapshot.plugins.filter((plugin) => plugin && !plugin.revoked) : [];
  const actions = Array.isArray(snapshot?.actions) ? snapshot.actions : [];
  const counts = new Map();
  for (const plugin of plugins) {
    for (const category of Array.isArray(plugin.categories) ? plugin.categories : []) {
      counts.set(category, (counts.get(category) ?? 0) + 1);
    }
  }

  const items = [
    {
      id: "home",
      title: isZh ? "插件市场" : "Plugin Market",
      subtitle: isZh ? "浏览官方与社区插件" : "Browse official and community plugins",
      icon: "store",
      keywords: ["插件市场", "应用市场", "市场", "plugin market", "market", "store", "plugins"],
    },
  ];

  for (const category of CATEGORIES) {
    const count = counts.get(category.id) ?? 0;
    const countText = count > 0 ? (isZh ? `${count} 个插件` : `${count} plugin${count === 1 ? "" : "s"}`) : isZh ? "直达插件市场分类" : "Open category in Plugin Market";
    items.push({
      id: `category:${category.id}`,
      title: isZh ? `插件市场 · ${category.zh}` : `Market · ${category.en}`,
      subtitle: countText,
      icon: "store",
      keywords: [category.zh, category.en, category.id, "插件市场", "应用市场", "市场", "market", "store"],
    });
  }

  if (actions.length > 0) {
    items.push({
      id: "category:actions",
      title: isZh ? "插件市场 · 动作" : "Market · Actions",
      subtitle: isZh ? `${actions.length} 个动作` : `${actions.length} action${actions.length === 1 ? "" : "s"}`,
      icon: "store",
      keywords: ["动作", "actions", "插件市场", "应用市场", "market", "store"],
    });
  }

  for (const plugin of plugins) {
    if (typeof plugin.name !== "string" || !plugin.name) continue;
    const title = pick(plugin.displayName, locale) || plugin.name;
    const description = pick(plugin.description, locale);
    const installed = Boolean(plugin.installedVersion);
    const subtitle = installed ? (description ? `${isZh ? "已安装" : "Installed"} · ${description}` : isZh ? "已安装" : "Installed") : description || plugin.name;
    const categoryWords = (Array.isArray(plugin.categories) ? plugin.categories : []).flatMap((id) => {
      const matched = CATEGORIES.find((item) => item.id === id);
      return matched ? [matched.zh, matched.en] : [id];
    });
    const extraKeywords = Array.isArray(plugin.keywords) ? plugin.keywords.filter((word) => typeof word === "string") : [];
    items.push({
      id: `plugin:${plugin.name}`,
      title,
      subtitle,
      icon: "store",
      keywords: [...others(plugin.displayName, locale), plugin.name, ...categoryWords, ...extraKeywords, "插件市场", "market"],
    });
  }

  return items;
}

export function marketSource(market) {
  return {
    id: MARKET_SOURCE,
    label: LABEL,
    icon: "store",
    keyword: "m",
    order: 75,
    items: async ({ locale }) => {
      let snapshot = null;
      if (market && typeof market.catalog === "function") {
        try {
          snapshot = await market.catalog();
        } catch {
          snapshot = null;
        }
      }
      return marketItems(snapshot, locale);
    },
    run: async () => ({ keepOpen: false }),
  };
}
