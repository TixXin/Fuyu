import { lazy } from "react";
import { addSettingsCategory } from "../../plugin-kernel/settingsCategories";
import { OWNER } from "./owner.ts";

const SyncSettingsPage = lazy(() => import("../SyncSettingsPage").then((m) => ({ default: m.SyncSettingsPage })));

addSettingsCategory("generalSync", SyncSettingsPage, OWNER);
