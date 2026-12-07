import type { IslandSettings } from "../../../lib/settings/types";
import { addSettingsCategory } from "../../plugin-kernel/settingsCategories";
import { AiServicesSettingsPage } from "../AiServicesSettingsPage";

type PageProps = {
  settings: IslandSettings;
};

addSettingsCategory("aiServices", ({ settings }: PageProps) => <AiServicesSettingsPage settings={settings} />);
