import { lazy } from "react";
import { addSettingsCategory } from "../../plugin-kernel/settingsCategories";
import { OWNER } from "./owner.ts";

const ActionsPage = lazy(() => import("../settings/ActionsPage").then((m) => ({ default: m.ActionsPage })));

addSettingsCategory("actions", () => <ActionsPage />, OWNER);
