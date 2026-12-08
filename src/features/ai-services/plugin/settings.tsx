import { addSettingsCategory } from "../../plugin-kernel/settingsCategories";
import { AiServicesSettingsPage } from "../AiServicesSettingsPage";

addSettingsCategory("aiServices", () => <AiServicesSettingsPage />);
