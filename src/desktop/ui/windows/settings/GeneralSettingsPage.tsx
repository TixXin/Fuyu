import type { ReactNode } from "react";
import type { LocaleCode } from "../../i18n";
import { BehaviorSettingsSection } from "./sections/BehaviorSettingsSection";
import { CrashLogsSection } from "./sections/CrashLogsSection";
import { DataSettingsSection } from "./sections/DataSettingsSection";
import { GraphicsCompatibilitySection } from "./sections/GraphicsCompatibilitySection";
import { GithubMirrorsSection } from "./sections/GithubMirrorsSection";
import { NetworkProxySection } from "./sections/NetworkProxySection";
import { SystemPermissionsSection } from "./sections/SystemPermissionsSection";
import { loadSaveDirectory, saveSaveDirectory } from "../../features/todos/storage";
import { sameDirectory } from "../../features/todos/saveDirectory";
import type { IslandSettings } from "../../lib/settings/types";
import { useLaunchAtStartup } from "./useLaunchAtStartup";
import { DesktopFormsSection } from "./sections/DesktopFormsSection";
import { useDesktopForms } from "./useDesktopForms";
import { useTrayIconVisible } from "./useTrayIconVisible";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { settingsSections } from "./slots/sectionSlot";

function moveTodoFolder(from: string, to: string) {
  const join = (home: string) => {
    const trimmed = home.replace(/[\\/]+$/, "");
    const sep = trimmed.includes("/") && !trimmed.includes("\\") ? "/" : "\\";
    return `${trimmed}${sep}todo`;
  };
  if (sameDirectory(loadSaveDirectory(), join(from))) saveSaveDirectory(join(to));
}

export type GeneralTab = "general" | "generalNetwork" | "generalData";

type GeneralSectionProps = {
  locale: LocaleCode;
  settings: IslandSettings;
  layoutSwitch?: ReactNode;
  onLocaleChange: (locale: LocaleCode) => void;
  onSettingsChange: (settings: IslandSettings) => void;
};

function StartupSection({ locale, layoutSwitch, onLocaleChange }: GeneralSectionProps) {
  const [launchAtStartup, updateLaunchAtStartup, launchAtStartupError] = useLaunchAtStartup();
  const [trayIconVisible, updateTrayIconVisible] = useTrayIconVisible();
  const { island } = useDesktopForms();

  return (
    <BehaviorSettingsSection
      launchAtStartup={launchAtStartup}
      launchAtStartupError={launchAtStartupError}
      trayIconVisible={trayIconVisible || !island}
      trayIconLocked={!island}
      locale={locale}
      layoutSwitch={layoutSwitch}
      onLaunchAtStartupChange={updateLaunchAtStartup}
      onTrayIconVisibleChange={updateTrayIconVisible}
      onLocaleChange={onLocaleChange}
    />
  );
}

function DataSection() {
  return <DataSettingsSection onMoved={moveTodoFolder} />;
}

const sections = settingsSections<GeneralSectionProps, GeneralTab>();

sections.add({ id: "general.startup", category: "general", order: 10, component: StartupSection });
sections.add({ id: "general.desktopForms", category: "general", order: 20, component: DesktopFormsSection });
sections.add({ id: "generalNetwork.proxy", category: "generalNetwork", order: 10, component: NetworkProxySection });
sections.add({ id: "generalNetwork.githubMirrors", category: "generalNetwork", order: 20, component: GithubMirrorsSection });
sections.add({ id: "general.permissions", category: "general", order: 30, component: SystemPermissionsSection });
sections.add({ id: "generalData.data", category: "generalData", order: 10, component: DataSection });
sections.add({ id: "generalData.crashLogs", category: "generalData", order: 20, component: CrashLogsSection });
sections.add({ id: "generalData.graphics", category: "generalData", order: 25, component: GraphicsCompatibilitySection });

export function GeneralSettingsPage({ tab, ...props }: GeneralSectionProps & { tab: GeneralTab }) {
  return <SlotView slot={sections} group={tab} props={props} />;
}
