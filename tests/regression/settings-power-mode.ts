import { act } from "react";
import type { SettingsCategory } from "../../src/windows/settings/categories";

type Check = (condition: unknown, message: string) => void;

export async function checkPowerMode(check: Check, openPage: (category: SettingsCategory) => Promise<void>) {
  const row = [...document.querySelectorAll<HTMLElement>(".settings-row")].find(
    (item) => item.querySelector(".settings-row__title")?.textContent === "省电模式",
  );
  const button = (label: string) =>
    [...(row?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((item) => item.textContent === label);
  const saved = () => (JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { powerMode?: string }).powerMode;

  check(button("智能")?.getAttribute("aria-pressed") === "true", "Power mode defaults to Smart");
  await act(async () => {
    button("省电")?.click();
  });
  check(
    button("省电")?.getAttribute("aria-pressed") === "true" &&
      saved() === "saver" &&
      document.documentElement.dataset.powerMotion === "reduce",
    "Switching power mode to Power saver saves it and enables reduced motion",
  );

  await openPage("general");
  check(
    document.documentElement.dataset.powerMotion === "reduce",
    "Power saver reduced motion stays active after leaving the Behavior page",
  );

  await openPage("behavior");
  const restoredRow = [...document.querySelectorAll<HTMLElement>(".settings-row")].find(
    (item) => item.querySelector(".settings-row__title")?.textContent === "省电模式",
  );
  const smartButton = [...(restoredRow?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find(
    (item) => item.textContent === "智能",
  );
  await act(async () => {
    smartButton?.click();
  });
  check(
    saved() === "smart" && document.documentElement.dataset.powerMotion === undefined,
    "Switching power mode back to Smart restores saved mode and clears reduced motion",
  );
}
