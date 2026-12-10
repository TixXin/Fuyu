export const TOOLS_OFF_KEY = "toolsOff";

export type LocalApiPluginTool = {
  key: string;
  name: string;
  plugin: string;
  pluginName: string;
  title: { "zh-CN": string; en: string };
  description: string;
  readOnly: boolean;
};

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

function titleOf(value: unknown, fallback: string): LocalApiPluginTool["title"] {
  if (!isRecord(value)) return { "zh-CN": fallback, en: fallback };
  const zh = typeof value["zh-CN"] === "string" && value["zh-CN"] ? value["zh-CN"] : null;
  const en = typeof value.en === "string" && value.en ? value.en : null;
  return { "zh-CN": zh ?? en ?? fallback, en: en ?? zh ?? fallback };
}

export function normalizePluginTools(payload: unknown): LocalApiPluginTool[] {
  const list = isRecord(payload) && Array.isArray(payload.tools) ? payload.tools : [];
  return list.flatMap((item) => {
    if (!isRecord(item) || typeof item.key !== "string" || typeof item.name !== "string" || typeof item.plugin !== "string") return [];
    const tool = typeof item.tool === "string" ? item.tool : item.name;
    return [
      {
        key: item.key,
        name: item.name,
        plugin: item.plugin,
        pluginName: typeof item.pluginName === "string" && item.pluginName ? item.pluginName : item.plugin,
        title: titleOf(item.title, tool),
        description: typeof item.description === "string" ? item.description : "",
        readOnly: item.readOnly === true,
      },
    ];
  });
}

export function toolsOffOf(value: unknown): string[] {
  if (typeof value !== "string") return [];
  try {
    const parsed: unknown = JSON.parse(value);
    return Array.isArray(parsed) ? parsed.filter((item): item is string => typeof item === "string") : [];
  } catch {
    return [];
  }
}

export function toolsOffValue(off: readonly string[], key: string, enabled: boolean): string | null {
  const next = new Set(off);
  if (enabled) next.delete(key);
  else next.add(key);
  return next.size === 0 ? null : JSON.stringify([...next].sort());
}
