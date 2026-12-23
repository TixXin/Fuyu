import { act } from "react";

type Check = (condition: unknown, message: string) => void;

export async function checkGameModeApps(check: Check) {
  const saved = () => (JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { gameModeApps?: { process: string; name: string; action: string }[] }).gameModeApps ?? [];
  const chips = () => [...document.querySelectorAll<HTMLButtonElement>("[data-app-picker='game-mode-app'] .game-apps__chip")];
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
  const manual = () => input!.closest(".settings-row")!.querySelector("[role='alert']")?.textContent ?? "";
  check(listed() === "cs2.exe" && input!.value === "CS2" && manual() === "名单里已经有这个应用。", "Typing a process already on the list in another case adds nothing and says why");
  await act(async () => {
    setValue.call(input, "valorant.exe");
    input!.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await act(async () => { input!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  check(listed() === "cs2.exe|valorant.exe" && input!.value === "" && manual() === "", "Typing a process name and pressing Enter adds it and clears the field");

  for (const process of ["cs2.exe", "valorant.exe"]) {
    await act(async () => { document.querySelector<HTMLButtonElement>(`[data-game-app="${process}"] .game-apps__icon`)!.click(); });
  }
  check(saved().length === 0 && listed() === "" && chipNames() === "Counter-Strike 2|OBS Studio|notepad.exe", "Removing every app empties the saved list and offers the recent apps again");
}

export async function checkNotFullscreenApps(check: Check) {
  const settings = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { gameModeApps?: unknown[]; notFullscreenApps?: { process: string; name: string }[] };
  const saved = () => settings().notFullscreenApps ?? [];
  const chips = () => [...document.querySelectorAll<HTMLButtonElement>("[data-app-picker='not-fullscreen-app'] .game-apps__chip")];
  const listed = () => [...document.querySelectorAll<HTMLElement>("[data-not-fullscreen-app]")].map((item) => item.dataset.notFullscreenApp).join("|");
  const titles = [...document.querySelectorAll(".settings-group__title")].map((item) => item.textContent);
  check(titles.indexOf("不当全屏") === titles.indexOf("按应用") + 1 && titles.includes("按应用"), "The Not full screen group follows the By app group");
  for (let tries = 0; tries < 40 && chips().length === 0; tries += 1) await act(async () => { await new Promise((resolve) => setTimeout(resolve, 50)); });
  check(chips().length === 2, "Programs that are running are offered");

  await act(async () => { chips()[1].click(); });
  const added = "A-Very-Long-Player-Name-Win64-Shipping.exe";
  check(listed() === added && saved()[0]?.process === added && !("action" in saved()[0]), "Clicking a running program saves it to its own list");
  check((settings().gameModeApps ?? []).length === 0 && chips().length === 1, "The By app list stays as it was and the program is no longer offered");

  const input = document.querySelector<HTMLInputElement>("#not-fullscreen-app-input")!;
  const enter = async (typed: string) => {
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, typed);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(async () => { input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  };
  const said = () => input.closest(".settings-row")!.querySelector("[role='alert']")?.textContent ?? "";
  await enter('"C:\\My Apps\\player.exe"');
  check(listed() === `${added}|player.exe` && saved()[1]?.name === "player.exe" && said() === "" && input.value === "", "A pasted path is added as the name of the program");
  await act(async () => { document.querySelector<HTMLButtonElement>('[data-not-fullscreen-app="player.exe"] .game-apps__icon')!.click(); });
  await enter("C:\\My Apps\\");
  check(listed() === added && said() !== "" && input.value === "C:\\My Apps\\", "A folder is not added, stays in the field and is explained");

  const group = document.querySelector<HTMLElement>("[data-app-picker='not-fullscreen-app']")!.closest<HTMLElement>(".settings-group")!;
  group.style.width = "300px";
  const edge = group.getBoundingClientRect().right + 1;
  const outside = [...group.querySelectorAll<HTMLElement>("button, input, .settings-row__title")].filter((item) => item.getBoundingClientRect().right > edge);
  check(outside.length === 0, `Nothing sticks out of the group in a narrow window${outside.map((item) => ` ${item.className}`).join("")}`);
  group.style.width = "";
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  check(said() === "", "The explanation goes away once the text changes");

  await act(async () => { document.querySelector<HTMLButtonElement>(`[data-not-fullscreen-app="${added}"] .game-apps__icon`)!.click(); });
  check(saved().length === 0 && listed() === "" && chips().length === 2, "Removing the program empties the list and offers it again");
}
