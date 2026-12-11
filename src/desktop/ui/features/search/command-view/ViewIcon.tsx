import type { ViewIcon as ViewIconValue } from "@fuyu/plugin-services";
import { PLUGIN_BASE } from "../../plugin-kernel/pluginBase";
import { SearchIcon } from "../SearchIcon";
import { imageSrc } from "./viewModel.ts";

export function ViewIcon({ icon, plugin, fallback }: { icon?: ViewIconValue | null; plugin: string; fallback?: string }) {
  if (icon && typeof icon === "object") {
    const src = imageSrc(PLUGIN_BASE, plugin, icon.image);
    if (src) return <img className="search-icon search-view__image" src={src} alt="" draggable={false} />;
    return <SearchIcon icon={fallback ?? null} />;
  }
  return <SearchIcon icon={icon ?? null} fallback={fallback ?? null} />;
}
