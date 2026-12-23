import { act } from "react";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";

type Check = (condition: unknown, message: string) => void;

const saved = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as IslandSettings;
const rowOf = (title: string) => [...document.querySelectorAll<HTMLElement>(".editor-panel .settings-row")].find((row) => row.querySelector(".settings-row__title")?.textContent === title);
const switchOf = (title: string) => rowOf(title)?.querySelector<HTMLInputElement>("input[role='switch']");
const click = (target: HTMLElement | null | undefined) => act(async () => { target!.click(); });

export const tuckModeButton = (label: string) => [...(rowOf("自动贴边隐藏")?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((button) => button.textContent === label);

const SCENES = ["全屏时贴边隐藏", "前台窗口最大化时自动贴边", "浏览器在前台时自动贴边", "指定的软件在前台时自动贴边"];

export async function checkTuckModes(check: Check) {
  const pressed = () => ["从不", "只在这些时候", "闲着就收"].filter((label) => tuckModeButton(label)?.getAttribute("aria-pressed") === "true").join();
  const scenesOn = () => SCENES.filter((title) => switchOf(title)?.checked).join();
  const says = () => rowOf("自动贴边隐藏")?.querySelector(".settings-row__description")?.textContent ?? "";
  const list = () => document.querySelector("[data-app-picker='game-mode-app']");

  check(pressed() === "只在这些时候" && scenesOn() === [SCENES[0], SCENES[3]].join() && !rowOf("闲置多久") && list(), "The defaults read as only at chosen times: full screen and the listed apps");
  await click(switchOf(SCENES[1]));
  await click(tuckModeButton("从不"));
  check(pressed() === "从不" && !saved().gameAutoTuck && !saved().maximizedAutoTuck && !saved().appAutoTuck && !saved().autoTuck && SCENES.every((title) => !rowOf(title)) && !list(), "Never turns every case off and puts them and the list away");
  await click(tuckModeButton("只在这些时候"));
  check(pressed() === "只在这些时候" && scenesOn() === [SCENES[0], SCENES[1], SCENES[3]].join(), "Going back restores the cases chosen before, not only full screen");
  await click(tuckModeButton("闲着就收"));
  check(pressed() === "闲着就收" && saved().autoTuck && scenesOn() === [SCENES[0], SCENES[1], SCENES[3]].join() && rowOf("这些时候也收"), "When idle keeps the cases, listed as times it also tucks");
  await click(tuckModeButton("只在这些时候"));

  await click(switchOf(SCENES[1]));
  const before = says();
  await click(switchOf(SCENES[0]));
  check(pressed() === "只在这些时候" && rowOf(SCENES[0]) && says() !== before && says().includes("不会自己贴边"), "Turning off the last case keeps the choices in view and says the island no longer tucks by itself");
  await click(switchOf(SCENES[0]));
  check(says() === before && saved().gameAutoTuck, "Picking a case again takes the note away");
}
