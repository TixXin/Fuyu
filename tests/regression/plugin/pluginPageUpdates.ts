import { TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import { locale } from "./pluginPageMocks";

interface UpdateCheckTools {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  press: (element: Element, key: string) => Promise<void>;
  settle: () => Promise<void>;
  within: (key: string, selector: string) => HTMLElement | null;
  row: (key: string, id: string) => HTMLElement | null;
  rowAction: (key: string, id: string, action: string) => HTMLElement | null | undefined;
  dialog: (id: string) => HTMLElement | null;
}

export async function checkUpdates({ check, click, press, settle, within, row, rowAction, dialog }: UpdateCheckTools) {
  const updates = within("update", "[data-banner='updates']");
  check(updates?.textContent!.includes(locale === "en" ? "Pomodoro v1.1.0" : "番茄钟 v1.1.0") && row("update", "@fuyu/pomodoro")?.querySelector("[data-note='update']"), "Update: a banner names the update and the row carries it");
  await click(updates!.querySelector("[data-action='update-all']"));
  await settle();
  const bannerModal = document.querySelector<HTMLElement>("[data-install-modal='@fuyu/pomodoro']");
  check(bannerModal, "With one update the banner's button opens the same confirmation as the row");
  await press(bannerModal!, "Escape");
  await click(row("update", "@fuyu/pomodoro")?.querySelector(".plugin-row__name"));
  await settle();
  const pomodoro = dialog("@fuyu/pomodoro")!;
  check(pomodoro.querySelector("[data-plugin-window-rules='@fuyu/pomodoro']") && pomodoro.querySelector("[data-plugin-surface-prefs='@fuyu/pomodoro']"), "A plugin that opens windows and uses the island surface has its switches");
  check(!pomodoro.textContent!.includes(TRANSLATIONS[locale].settings.pluginSurface.glowLabel), "Without a notch there is no notch switch");
  await press(pomodoro, "Escape");
  await click(rowAction("update", "@fuyu/pomodoro", "update"));
  await settle();
  const updateModal = document.querySelector<HTMLElement>("[data-install-modal='@fuyu/pomodoro']");
  check(updateModal, "Updating from the row asks for confirmation first");
  await press(updateModal!, "Escape");
}
