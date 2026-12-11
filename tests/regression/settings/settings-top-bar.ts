import { act } from "react";
import type { SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { until } from "../shared/pollUntil";
import { islandTopInset } from "../shared/settingsMocks";
import { checkPositionRowsFit } from "./settings-position-fit";

function topBarRow() {
  return [...document.querySelectorAll<HTMLElement>(".settings-row")].find(
    (row) => row.querySelector(".settings-row__title")?.textContent === "顶部栏",
  );
}

function optionButton(label: string) {
  return [...(topBarRow()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find(
    (button) => button.textContent === label,
  );
}

function diagramOffset() {
  return document.querySelector<HTMLElement>(".position-diagram__screen--active .position-diagram__island")?.style.getPropertyValue("--position-offset");
}

export async function checkTopBarPlacement(
  check: (condition: unknown, message: string) => void,
  openPage: (category: SettingsCategory) => Promise<void>,
) {
  check(!topBarRow() && !document.querySelector(".position-diagram__menu-bar"), "Windows hides the top bar placement option when no display has a top work-area inset");
  islandTopInset.value = true;
  try {
    await openPage("theme");
    await openPage("appearance");
    await until(() => Boolean(topBarRow()));
    check(
      Boolean(document.querySelector(".position-diagram__menu-bar"))
        && optionButton("放在顶部栏下面")?.getAttribute("aria-pressed") === "true"
        && diagramOffset() === "7px",
      "With a top work-area inset, Windows shows Top bar defaulting to Below the top bar",
    );
    await act(async () => { optionButton("压在顶部栏上")?.click(); });
    const saved = JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { menuBarPlacement?: string; topEdgeLayoutVersion?: number };
    check(
      optionButton("压在顶部栏上")?.getAttribute("aria-pressed") === "true"
        && diagramOffset() === "0px"
        && saved.menuBarPlacement === "notch"
        && saved.topEdgeLayoutVersion === 2,
      "Choosing Over the top bar saves notch placement and aligns the diagram island flush with the top",
    );
    await act(async () => { optionButton("放在顶部栏下面")?.click(); });
    await checkPositionRowsFit(check);
  } finally {
    islandTopInset.value = false;
  }
  await openPage("theme");
  await openPage("appearance");
}
