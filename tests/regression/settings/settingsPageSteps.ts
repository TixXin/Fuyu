import { entryOf, pagesUnderTab, parentOf, sidebarItemOf, tabLeadOf, type SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";

const NOTICE_SOURCES: Partial<Record<SettingsCategory, string>> = {
  agentAlerts: "agents",
  messages: "messages",
  todosReminders: "todos",
  calendarAlerts: "calendar",
  timerAlerts: "timer",
  behaviorAlerts: "system",
};

export function settingsPageSteps(page: SettingsCategory): string[] {
  const lead = tabLeadOf(page);
  const steps = [`.settings-sidebar__item[data-category='${sidebarItemOf(page)}']`];
  if (page === "changed") steps.push(".changed-settings-open");
  else if (entryOf(page)) steps.push(`.settings-tabs__tab[data-tab='${lead}'], .settings-content[data-page='${lead}']:not(:has(.settings-tabs)) .settings-page__header`);
  else if (parentOf(page)) steps.push(".settings-tabs__tab[data-tab='noticeCenter']", `.notice-source[data-source='${NOTICE_SOURCES[lead]}'] .notice-source__open`);
  if (pagesUnderTab(lead).length > 1) steps.push(`.settings-subtabs__tab[data-subtab='${page}']`);
  return steps;
}

export const openSettingsPageId = () => document.querySelector<HTMLElement>(".settings-content")?.dataset.page as SettingsCategory | undefined;

export function shownPageContent(page: SettingsCategory): HTMLElement | undefined {
  if (openSettingsPageId() !== page) return undefined;
  return [...document.querySelectorAll<HTMLElement>(".editor-panel :is(.settings-group, .settings-section, .plugin-page)")].find((element) => element.getClientRects().length > 0);
}
