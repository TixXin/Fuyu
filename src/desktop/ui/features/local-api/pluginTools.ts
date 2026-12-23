export const TOOLS_OFF_KEY = "toolsOff";
export const TOOLS_ON_KEY = "toolsOn";

export type LocalApiPluginTool = {
  key: string;
  name: string;
  plugin: string;
  pluginName: string;
  title: { "zh-CN": string; en: string };
  description: string;
  readOnly: boolean;
  official: boolean;
  schemaLength: number;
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
        official: item.official === true,
        schemaLength: typeof item.schemaLength === "number" ? item.schemaLength : 0,
      },
    ];
  });
}

export function toolKeysOf(value: unknown): string[] {
  if (typeof value !== "string") return [];
  try {
    const parsed: unknown = JSON.parse(value);
    return Array.isArray(parsed) ? parsed.filter((item): item is string => typeof item === "string") : [];
  } catch {
    return [];
  }
}

export function toolKeysValue(keys: readonly string[], key: string, listed: boolean): string | null {
  const next = new Set(keys);
  if (listed) next.add(key);
  else next.delete(key);
  return next.size === 0 ? null : JSON.stringify([...next].sort());
}

export type ToolChoices = { off: readonly string[]; on: readonly string[] };

export function toolEnabled(tool: Pick<LocalApiPluginTool, "key" | "official">, { off, on }: ToolChoices): boolean {
  return !off.includes(tool.key) && (tool.official || on.includes(tool.key));
}

export function toolSwitch(tool: Pick<LocalApiPluginTool, "key" | "official">, choices: ToolChoices, enabled: boolean): [string, string | null][] {
  const changes: [string, string | null][] = [];
  if (tool.official || (enabled && choices.off.includes(tool.key))) changes.push([TOOLS_OFF_KEY, toolKeysValue(choices.off, tool.key, !enabled)]);
  if (!tool.official) changes.push([TOOLS_ON_KEY, toolKeysValue(choices.on, tool.key, enabled)]);
  return changes;
}

export function afterSwitch({ off, on }: ToolChoices, changes: readonly [string, string | null][]): ToolChoices {
  const next = new Map(changes);
  return {
    off: next.has(TOOLS_OFF_KEY) ? toolKeysOf(next.get(TOOLS_OFF_KEY)) : off,
    on: next.has(TOOLS_ON_KEY) ? toolKeysOf(next.get(TOOLS_ON_KEY)) : on,
  };
}
