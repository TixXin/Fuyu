import { lazy } from "react";
import { addSettingsCategory } from "../../plugin-kernel/settingsCategories";

const AiServicesSettingsPage = lazy(() => import("../AiServicesSettingsPage").then((m) => ({ default: m.AiServicesSettingsPage })));

addSettingsCategory("aiServices", () => <AiServicesSettingsPage />);
