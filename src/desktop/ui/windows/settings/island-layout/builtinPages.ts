import { Bot, Languages, MessageCircle, type LucideIcon } from "lucide-react";
import type { IslandPageLayoutMeta } from "../../../features/plugin-kernel/layoutPreviewRegistry";
import type { PlatformFeature } from "../../../lib/platform";
import type { IslandSettings } from "../../../lib/settings/types";
import type { SettingsIslandPagesText } from "../../../i18n/sections/settings/islandPages";

type BuiltinPageId = keyof SettingsIslandPagesText["page"];

export type BuiltinPageEntry = {
  id: BuiltinPageId;
  owner: string;
  icon: LucideIcon;
  shortcutOrder: number;
  headerDot: boolean;
  platform?: PlatformFeature;
  fallback?: (settings: IslandSettings) => boolean;
  needs?: (settings: IslandSettings) => boolean;
};

type FeaturePageDefinition = {
  id: string;
  shortcutOrder?: number;
  icon?: LucideIcon;
  headerDot?: boolean;
  onDemand?: boolean;
  layoutPreview?: IslandPageLayoutMeta;
};

const FALLBACK_META: Readonly<Record<string, IslandPageLayoutMeta>> = {
  qq: { owner: "messages", icon: MessageCircle, headerDot: false },
  translation: {
    owner: "translation",
    icon: Languages,
    headerDot: false,
    platform: "translation",
    fallback: (settings) => settings.translationEnabled,
    needs: (settings) => settings.translationTarget === "island",
  },
};

function ownerFromModulePath(modulePath: string): string {
  const match = /\/features\/([^/]+)\/plugin\/page\.ts$/.exec(modulePath);
  return match?.[1] ?? "";
}

const modules = import.meta.glob<{ islandPage?: FeaturePageDefinition }>("../../../features/*/plugin/page.ts", { eager: true });

export const BUILTIN_PAGES: readonly BuiltinPageEntry[] = Object.entries(modules)
  .flatMap(([path, mod]): BuiltinPageEntry[] => {
    const page = mod.islandPage;
    if (!page || page.onDemand) return [];
    const meta = page.layoutPreview ?? FALLBACK_META[page.id];
    const owner = meta?.owner ?? ownerFromModulePath(path);
    if (!owner) return [];
    return [{
      id: page.id as BuiltinPageId,
      owner,
      icon: meta?.icon ?? page.icon ?? Bot,
      shortcutOrder: page.shortcutOrder ?? 999,
      headerDot: meta?.headerDot ?? page.headerDot ?? false,
      ...(meta?.platform ? { platform: meta.platform } : {}),
      ...(meta?.fallback ? { fallback: meta.fallback } : {}),
      ...(meta?.needs ? { needs: meta.needs } : {}),
    }];
  })
  .sort((a, b) => a.shortcutOrder - b.shortcutOrder);
