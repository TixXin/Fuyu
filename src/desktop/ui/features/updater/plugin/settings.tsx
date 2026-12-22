import { lazy } from "react";
import { settingsSections } from "../../plugin-kernel/settingsSlots";
import { CommunitySection } from "../community/CommunitySection";
import { UpdateSettingsSection } from "../UpdateSettingsSection";
import { VersionHistory } from "../VersionHistory";
import { OWNER } from "./owner.ts";

const ContributorsSection = lazy(() => import("../contributors/ContributorsSection").then((m) => ({ default: m.ContributorsSection })));

function HistorySection() {
  return <VersionHistory />;
}

const sections = settingsSections<object, "about" | "aboutChangelog" | "aboutHelp" | "aboutContributors">();

sections.add({ id: "about.updates", category: "about", order: 10, component: UpdateSettingsSection }, OWNER);
sections.add({ id: "about.history", category: "aboutChangelog", order: 20, component: HistorySection }, OWNER);
sections.add({ id: "about.community", category: "aboutHelp", order: 10, component: CommunitySection }, OWNER);
sections.add({ id: "about.contributors", category: "aboutContributors", order: 10, component: ContributorsSection }, OWNER);
