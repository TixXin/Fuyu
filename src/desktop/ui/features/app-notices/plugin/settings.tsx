import { settingsSections } from "../../plugin-kernel/settingsSlots";
import { AppNoticesSettings } from "../AppNoticesSettings";
import { OWNER } from "./owner.ts";

const sections = settingsSections<object, "messagesIm">();

sections.add({ id: "messagesIm.appNotices", category: "messagesIm", order: 20, component: AppNoticesSettings }, OWNER);
