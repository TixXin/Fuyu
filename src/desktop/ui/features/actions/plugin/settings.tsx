import { addSettingsCategory } from "../../plugin-kernel/settingsCategories";
import { ActionsPage } from "../settings/ActionsPage";
import { OWNER } from "./owner.ts";

addSettingsCategory("actions", () => <ActionsPage />, OWNER);
