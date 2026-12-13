import { lazy } from "react";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { useTranslation } from "../../../i18n";
import { shortcutLabel } from "../../../lib/shortcut/shortcut";
import { useReportShortcutOwners } from "../../../lib/shortcut/useReportShortcutOwners";
import { AllShortcutsLink } from "../../../components/settings/AllShortcutsLink";
import { NoticeCenterLinkGroup } from "../../../components/settings/NoticeCenterLinkGroup";
import { addSettingsCategory, type SettingsCategory } from "../../plugin-kernel/settingsCategories";
import { noticeSources, settingsRunners, shortcutSections, type ShortcutsSectionProps } from "../../plugin-kernel/settingsSlots";
import { TimerShortcutRow } from "../TimerShortcutRow";
import { useTimerConfig } from "../useTimerConfig";
import { TimerNoticeSource } from "../TimerNoticeSource";
import { OWNER } from "./owner.ts";

const BreakRemindersGroup = lazy(() => import("../BreakRemindersGroup").then((m) => ({ default: m.BreakRemindersGroup })));
const TimerLayoutGroup = lazy(() => import("../TimerLayoutGroup").then((m) => ({ default: m.TimerLayoutGroup })));
const TimerSoundGroup = lazy(() => import("../TimerSoundGroup").then((m) => ({ default: m.TimerSoundGroup })));

function TimerShortcutGroup({ onOpenShortcuts }: { onOpenShortcuts: () => void }) {
  const text = useTranslation().timer.settings;
  const [{ shortcut }] = useTimerConfig();
  return (
    <SettingsGroup>
      <SettingsRow searchable={false} title={text.shortcut} description={shortcut ? shortcutLabel(shortcut) : text.shortcutOff} control={<AllShortcutsLink onOpen={onOpenShortcuts} />} />
    </SettingsGroup>
  );
}

function TimerPage({ onShowPage }: { onShowPage(page: SettingsCategory): void }) {
  return (
    <>
      <TimerLayoutGroup />
      <TimerShortcutGroup onOpenShortcuts={() => onShowPage("shortcuts")} />
      <NoticeCenterLinkGroup onOpen={() => onShowPage("timerAlerts")} />
    </>
  );
}

addSettingsCategory("timer", TimerPage, OWNER);
addSettingsCategory("timerAlerts", () => (
  <>
    <TimerSoundGroup />
    <BreakRemindersGroup />
  </>
), OWNER);

function TimerShortcutOwners() {
  const t = useTranslation();
  const [{ shortcut }] = useTimerConfig();
  useReportShortcutOwners("timer", 45, shortcut ? [{ id: "timer", label: `${t.timer.settings.shortcut} · ${t.timer.settings.title}`, shortcut }] : []);
  return null;
}

settingsRunners.add({ id: "timer.shortcut-owners", component: TimerShortcutOwners }, OWNER);

function TimerShortcutsSection({ takenBy }: ShortcutsSectionProps) {
  const text = useTranslation().timer.settings;
  const [{ shortcut }, update] = useTimerConfig();
  return (
    <SettingsGroup title={text.title} footer={text.shortcutHint}>
      <TimerShortcutRow shortcut={shortcut} takenBy={(next) => takenBy(next, "timer")} onChange={(next) => update("shortcut", next)} />
    </SettingsGroup>
  );
}

shortcutSections.add({ id: "shortcuts.timer", category: "shortcuts", order: 40, component: TimerShortcutsSection }, OWNER);
noticeSources.add({ id: "noticeCenter.timer", category: "noticeCenter", order: 50, component: TimerNoticeSource }, OWNER);
