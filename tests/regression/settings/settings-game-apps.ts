import { act } from "react";

type Check = (condition: unknown, message: string) => void;

export async function checkGameModeApps(check: Check) {
  const saved = () => (JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { gameModeApps?: { process: string; name: string; action: string }[] }).gameModeApps ?? [];
  const chips = () => [...document.querySelectorAll<HTMLButtonElement>("[data-game-apps-recent] .game-apps__chip")];
  const chipNames = () => chips().map((chip) => chip.querySelector(".game-apps__chip-name")?.textContent).join("|");
  const listed = () => [...document.querySelectorAll<HTMLElement>("[data-game-app]")].map((item) => item.dataset.gameApp).join("|");
  const titles = [...document.querySelectorAll(".settings-group__title")].map((item) => item.textContent);
  check(titles.includes("按应用") && Boolean(document.querySelector(".game-apps__empty")), "Behavior has a By app group that starts with an empty list");
  for (let tries = 0; tries < 40 && chips().length === 0; tries += 1) await act(async () => { await new Promise((resolve) => setTimeout(resolve, 50)); });
  check(chipNames() === "Counter-Strike 2|OBS Studio|notepad.exe", "Recently used apps are offered by name, most recent first");

  await act(async () => { chips()[0].click(); });
  check(listed() === "cs2.exe" && saved()[0]?.action === "both" && saved()[0]?.name === "Counter-Strike 2", "Clicking a recent app adds it to the list as tuck and do not disturb");
  check(chipNames() === "OBS Studio|notepad.exe", "An app on the list is no longer offered");

  const input = document.querySelector<HTMLInputElement>("#game-mode-app-input");
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    setValue.call(input, "CS2");
    input!.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await act(async () => { input!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  check(listed() === "cs2.exe", "Typing a process already on the list in another case adds nothing");
  await act(async () => {
    setValue.call(input, "valorant.exe");
    input!.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await act(async () => { input!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  check(listed() === "cs2.exe|valorant.exe" && input!.value === "", "Typing a process name and pressing Enter adds it and clears the field");

  for (const process of ["cs2.exe", "valorant.exe"]) {
    await act(async () => { document.querySelector<HTMLButtonElement>(`[data-game-app="${process}"] .game-apps__icon`)!.click(); });
  }
  check(saved().length === 0 && listed() === "" && chipNames() === "Counter-Strike 2|OBS Studio|notepad.exe", "Removing every app empties the saved list and offers the recent apps again");
}
