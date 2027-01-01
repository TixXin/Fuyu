import { Gauge } from "lucide-react";
import type { BuiltinWidget } from "../../plugin-kernel/widgetCatalog";
import { OWNER } from "./owner.ts";

export const OPEN_USAGE_SETTINGS_ACTION = "claude-usage.open-settings";
export const OPEN_AGENTS_ACTION = "agents.open-page";

export const CLAUDE_CODE_WIDGET: BuiltinWidget = {
  id: "usage:claudeCode",
  owner: OWNER,
  icon: Gauge,
  group: "usage",
  sizes: ["bar", "s"],
  order: 50,
  label: (t) => t.islandWidgets.widgets.usage("Claude Code"),
};

export const CODEX_WIDGET: BuiltinWidget = {
  id: "usage:codex",
  owner: OWNER,
  icon: Gauge,
  group: "usage",
  sizes: ["bar", "s"],
  order: 51,
  label: (t) => t.islandWidgets.widgets.usage("Codex"),
};

export const ANTIGRAVITY_WIDGET: BuiltinWidget = {
  id: "usage:antigravity",
  owner: OWNER,
  icon: Gauge,
  group: "usage",
  sizes: ["bar", "s"],
  order: 52,
  label: (t) => t.islandWidgets.widgets.usage("Antigravity"),
};

export const GLM_WIDGET: BuiltinWidget = {
  id: "usage:glm",
  owner: OWNER,
  icon: Gauge,
  group: "usage",
  sizes: ["bar", "s"],
  order: 53,
  label: (t) => t.islandWidgets.widgets.usage("GLM"),
};

export const KIMI_WIDGET: BuiltinWidget = {
  id: "usage:kimi",
  owner: OWNER,
  icon: Gauge,
  group: "usage",
  sizes: ["bar", "s"],
  order: 54,
  label: (t) => t.islandWidgets.widgets.usage("Kimi"),
};

export const CURSOR_WIDGET: BuiltinWidget = {
  id: "usage:cursor",
  owner: OWNER,
  icon: Gauge,
  group: "usage",
  sizes: ["bar", "s"],
  order: 55,
  label: (t) => t.islandWidgets.widgets.usage("Cursor"),
};

export const WORKBUDDY_USAGE_WIDGET: BuiltinWidget = {
  id: "usage:workbuddy",
  owner: OWNER,
  icon: Gauge,
  group: "usage",
  sizes: ["bar", "s"],
  order: 56,
  label: (t) => t.islandWidgets.widgets.usage("WorkBuddy"),
};

export const islandWidgets: readonly BuiltinWidget[] = [
  CLAUDE_CODE_WIDGET,
  CODEX_WIDGET,
  ANTIGRAVITY_WIDGET,
  GLM_WIDGET,
  KIMI_WIDGET,
  CURSOR_WIDGET,
  WORKBUDDY_USAGE_WIDGET,
];
