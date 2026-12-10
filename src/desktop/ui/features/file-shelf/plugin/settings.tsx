import { lazy } from "react";
import { addSettingsCategory } from "../../plugin-kernel/settingsCategories";
import type { IslandSettings } from "../../../lib/settings/types";
import { OWNER } from "./owner.ts";

const ShelfSettingsPage = lazy(() => import("../ShelfSettingsPage").then((m) => ({ default: m.ShelfSettingsPage })));

type PageProps = {
  settings: IslandSettings;
  onSettingsChange(settings: IslandSettings): void;
};

addSettingsCategory("shelf", ({ settings, onSettingsChange }: PageProps) => <ShelfSettingsPage settings={settings} onSettingsChange={onSettingsChange} />, OWNER);
