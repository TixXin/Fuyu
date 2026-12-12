import { lazy, type ComponentType } from "react";
import { FeaturePageLink } from "../../../components/settings/FeaturePageLink";
import { NoticeCenterLinkGroup } from "../../../components/settings/NoticeCenterLinkGroup";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import { useReportShortcutOwners } from "../../../lib/shortcut/useReportShortcutOwners";
import { useShortcutOwners } from "../../../lib/shortcut/useShortcutOwners";
import { isBuiltinEnabled, switchBuiltinPlugin } from "../../plugin-kernel/builtinSwitches";
import { addSettingsCategory } from "../../plugin-kernel/settingsCategories";
import { noticeSources, settingsRunners, settingsSections, shortcutSections, type SettingsRunnerProps, type ShortcutsSectionProps } from "../../plugin-kernel/settingsSlots";
import { useBuiltinPlugins } from "../../plugin-kernel/useBuiltinPlugins";
import type { CalendarSettingsTab } from "../CalendarSettingsPage";
import { CalendarShortcutSection } from "../CalendarShortcutSection";
import { useCalendarJoinShortcut } from "../useCalendarShortcut";
import { CalendarNoticeSource } from "../CalendarNoticeSource";
import { OWNER } from "./owner.ts";

const CalendarSettingsPage = lazy(() => import("../CalendarSettingsPage").then((m) => ({ default: m.CalendarSettingsPage })));

type PageProps = {
  settings: IslandSettings;
  onSettingsChange(settings: IslandSettings): void;
  onShowPage(page: "calendarAlerts"): void;
};

type CalendarSectionProps = {
  settings: IslandSettings;
};

function CalendarShortcutOwners({ settings }: SettingsRunnerProps) {
  const t = useTranslation();
  const plugins = useBuiltinPlugins();
  const [shortcut] = useCalendarJoinShortcut();
  const enabled = isBuiltinEnabled(plugins, OWNER, settings.calendarEnabled);
  useReportShortcutOwners(
    "calendar",
    44,
    enabled && shortcut ? [{ id: "calendarJoin", label: t.settings.shortcuts.calendarJoinMeeting, shortcut, home: "calendar" }] : [],
  );
  return null;
}

function CalendarPageShortcutSection({ settings }: CalendarSectionProps) {
  const { takenBy } = useShortcutOwners(settings);
  return <CalendarShortcutSection takenBy={(next) => takenBy(next, "calendarJoin")} />;
}

function CalendarShortcutsPageSection({ settings, onSettingsChange, onOpenPage, takenBy }: ShortcutsSectionProps) {
  const t = useTranslation();
  const plugins = useBuiltinPlugins();
  const enabled = isBuiltinEnabled(plugins, OWNER, settings.calendarEnabled);
  return (
    <CalendarShortcutSection
      title={t.settings.categories.calendar}
      action={<FeaturePageLink page="calendar" onOpenPage={onOpenPage} />}
      enabled={enabled}
      takenBy={(next) => takenBy(next, "calendarJoin")}
      onTurnOn={() => {
        onSettingsChange({ ...settings, calendarEnabled: true });
        void switchBuiltinPlugin(OWNER, true);
      }}
    />
  );
}

const calendarSections = settingsSections<CalendarSectionProps, "calendar">();

const calendarPage = (tab: CalendarSettingsTab): ComponentType<PageProps> =>
  function CalendarPage({ settings, onSettingsChange, onShowPage }) {
    return (
      <>
        <CalendarSettingsPage tab={tab} settings={settings} onSettingsChange={onSettingsChange} />
        {tab === "calendar" ? <NoticeCenterLinkGroup onOpen={() => onShowPage("calendarAlerts")} /> : null}
      </>
    );
  };

addSettingsCategory("calendar", calendarPage("calendar"), OWNER);
addSettingsCategory("calendarAlerts", calendarPage("calendarAlerts"), OWNER);
calendarSections.add({ id: "calendar.shortcuts", category: "calendar", order: 40, component: CalendarPageShortcutSection }, OWNER);
shortcutSections.add({ id: "shortcuts.calendar", category: "shortcuts", order: 44, component: CalendarShortcutsPageSection }, OWNER);
settingsRunners.add({ id: "calendar.shortcut-owners", component: CalendarShortcutOwners }, OWNER);
noticeSources.add({ id: "noticeCenter.calendar", category: "noticeCenter", order: 40, component: CalendarNoticeSource }, OWNER);
