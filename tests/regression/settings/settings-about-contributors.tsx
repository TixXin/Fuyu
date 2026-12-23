import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { saveSettingsLayout } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { setContributorsDataset } from "../../../src/desktop/ui/features/updater/contributors/dataSource";
import { CONTRIBUTORS_VIEW_STORAGE_KEY } from "../../../src/desktop/ui/features/updater/contributors/storage";
import { FIXTURE_CONTRIBUTORS_DATASET } from "./contributorsFixture";
import "../shared/settingsMocks";
import { until } from "../shared/pollUntil";

const FIRST_LOAD_MS = 10_000;
const query = new URLSearchParams(location.search);
const showMode = query.has("show");
const lang = query.get("lang") === "en" ? "en" : "zh-CN";
const initialView = query.get("view");
const lightMode = query.get("theme") === "light";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
const clear = () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) localStorage.removeItem(key);
};
window.addEventListener("beforeunload", () => {
  setContributorsDataset(null);
  clear();
  for (const [key, value] of original) localStorage.setItem(key, value);
});
setContributorsDataset(FIXTURE_CONTRIBUTORS_DATASET);
clear();
localStorage.setItem(LOCALE_STORAGE_KEY, lang);
localStorage.setItem("fuyu-save-directory", "");
saveSettingsLayout("classic");
if (initialView) {
  localStorage.setItem(CONTRIBUTORS_VIEW_STORAGE_KEY, initialView);
}
if (lightMode) {
  localStorage.setItem("fuyu-settings", JSON.stringify({ themeMode: "light" }));
}

const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};

const click = async (target: HTMLElement | null | undefined) => {
  if (!target) throw new Error("Nothing to click");
  await act(async () => { target.click(); });
};

const typeSearch = async (value: string) => {
  const input = document.querySelector<HTMLInputElement>(".settings-sidebar__search input");
  if (!input) throw new Error("Missing sidebar search input");
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
};

const framesRequestedIn = async (ms: number) => {
  const request = window.requestAnimationFrame;
  let count = 0;
  window.requestAnimationFrame = (callback) => {
    count += 1;
    return request.call(window, callback);
  };
  await new Promise((resolve) => setTimeout(resolve, ms));
  window.requestAnimationFrame = request;
  return count;
};

const pressOn = async (target: HTMLElement | null, key: string) => {
  if (!target) throw new Error(`Missing target for ${key}`);
  await act(async () => {
    target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
  });
};

try {
  const root = document.getElementById("root")!;
  await act(async () => {
    createRoot(root).render(
      <StrictMode>
        <I18nProvider>
          <SettingsWindow />
        </I18nProvider>
      </StrictMode>,
    );
  });

  await until(() => Boolean(document.querySelector(".settings-sidebar__item[data-category='about']")), FIRST_LOAD_MS);

  if (showMode) {
    await click(document.querySelector<HTMLElement>(".settings-sidebar__item[data-category='about']"));
    await until(() => Boolean(document.querySelector(".settings-tabs__tab[data-tab='aboutContributors']")), FIRST_LOAD_MS);
    await click(document.querySelector<HTMLElement>(".settings-tabs__tab[data-tab='aboutContributors']"));
    await until(() => Boolean(document.querySelector(".contrib-page")), FIRST_LOAD_MS);
    if (lightMode) {
      document.documentElement.classList.add("island-light");
      document.querySelector(".settings-stage")?.classList.add("settings-stage--light");
    }
    document.documentElement.dataset.testResult = "passed";
  } else {
    await typeSearch("致谢");
    await until(() => Boolean(document.querySelector(".settings-sidebar__hit--tab[data-tab='aboutContributors']")));
    check(
      Boolean(document.querySelector(".settings-sidebar__hit--tab[data-tab='aboutContributors']")),
      "Settings search finds the Contributors tab by keyword",
    );
    await click(document.querySelector<HTMLElement>(".settings-sidebar__hit--tab[data-tab='aboutContributors']"));
    await until(() => Boolean(document.querySelector(".contrib-page")), FIRST_LOAD_MS);
    check(
      localStorage.getItem("fuyu-about-tab") === "contributors",
      "Opening the Contributors tab remembers it in fuyu-about-tab",
    );

    const viewPage = () => document.querySelector<HTMLElement>(".contrib-page");
    check(viewPage()?.dataset.contributorsView === "isles", "Contributors opens on Floating Isles by default");
    const isles = document.querySelectorAll<HTMLButtonElement>(".contrib-isle[data-isle-id]");
    check(isles.length === 10, "Floating Isles renders all fixture code contributors, issue reporters, and group members on the sea");
    const pipTexts = ["flyl1u", "TixXin", "ShengLin1001"].map(
      (id) => document.querySelector(`.contrib-isle[data-isle-id='${id}'] .contrib-isle__pip`)?.textContent ?? "",
    );
    check(pipTexts.join(",") === "起源,主创,核心", "Origin, Lead, and Core contributors show role corner badges");
    const reporterIsle = document.querySelector<HTMLButtonElement>(".contrib-isle[data-isle-id='reporter:reporter-beta']");
    check(Boolean(reporterIsle), "Floating Isles includes issue reporters");
    await click(reporterIsle);
    const inspector = () => document.querySelector<HTMLElement>(".contrib-isle-inspector");
    check(
      inspector()?.dataset.inspectorId === reporterIsle!.dataset.isleId
        && !inspector()?.querySelector(".contrib-isle-inspector__desc"),
      "Selecting a reporter updates the inspector and omits fabricated descriptions",
    );
    const groupIsle = document.querySelector<HTMLButtonElement>(".contrib-isle[data-isle-kind='group']");
    check(Boolean(groupIsle), "Floating Isles includes WeChat group members on the sea");
    await click(groupIsle);
    check(
      inspector()?.dataset.inspectorId === groupIsle!.dataset.isleId
        && !inspector()?.querySelector(".contrib-btn"),
      "Selecting a group member updates the inspector without a GitHub link",
    );

    await click(document.querySelector<HTMLElement>(".contrib-switcher__btn[data-view='credits']"));
    await until(() => viewPage()?.dataset.contributorsView === "credits");
    check(
      Boolean(document.querySelector(".contrib-credits__finale"))
        && localStorage.getItem(CONTRIBUTORS_VIEW_STORAGE_KEY) === "credits",
      "Clicking the switcher opens End Credits and persists view choice",
    );

    const roll = document.querySelector<HTMLElement>(".contrib-credits__viewport")!;
    const creditsButton = (label: string) =>
      [...document.querySelectorAll<HTMLElement>(".contrib-credits__controls .contrib-mini-btn")].find((button) => button.textContent === label);
    await until(() => roll.scrollTop > 2);
    await click(creditsButton("暂停"));
    const pausedAt = roll.scrollTop;
    check(await framesRequestedIn(300) === 0 && roll.scrollTop === pausedAt, "Paused credits stand still and ask for no animation frames");
    await click(creditsButton("继续"));
    await until(() => roll.scrollTop > pausedAt + 2);
    check(true, "Playing again continues from where the credits stopped");
    await click(creditsButton("跳至尾声"));
    check(await framesRequestedIn(300) === 0, "Finished credits ask for no animation frames");
    await click(creditsButton("重播"));
    check(roll.scrollTop < pausedAt + 2, "Replay starts from the top");
    await until(() => roll.scrollTop > 2);

    await pressOn(viewPage(), "ArrowRight");
    await until(() => viewPage()?.dataset.contributorsView === "tideline");
    check(
      document.querySelectorAll(".contrib-tide").length >= 6
        && localStorage.getItem(CONTRIBUTORS_VIEW_STORAGE_KEY) === "tideline",
      "ArrowRight switches from End Credits to Tideline",
    );

    await pressOn(viewPage(), "ArrowRight");
    await until(() => viewPage()?.dataset.contributorsView === "wall");
    const feedbackTile = document.querySelector<HTMLElement>(".contrib-stat-tile[data-stat-tile='feedback']");
    check(
      document.querySelectorAll(".contrib-stat-tile").length === 4
        && feedbackTile?.querySelector(".contrib-stat-tile__val")?.textContent === "108"
        && feedbackTile?.querySelector(".contrib-stat-tile__sub")?.textContent === "88 个社区议题 + 20 条群反馈"
        && localStorage.getItem(CONTRIBUTORS_VIEW_STORAGE_KEY) === "wall",
      "ArrowRight switches from Tideline to Thank-you Wall with non-maintainer issues + group feedback stats",
    );

    await click(document.querySelector<HTMLElement>(".contrib-filter-pill[data-wall-filter='code']"));
    check(
      document.querySelector(".contrib-filter-pill[data-wall-filter='code']")?.getAttribute("aria-pressed") === "true"
        && document.querySelectorAll(".contrib-bento-card").length >= 2,
      "Wall category filter narrows cards to the chosen contribution type",
    );

    await pressOn(viewPage(), "ArrowLeft");
    await until(() => viewPage()?.dataset.contributorsView === "tideline");
    check(viewPage()?.dataset.contributorsView === "tideline", "ArrowLeft switches back to Tideline");

    await click(document.querySelector<HTMLElement>(".contrib-switcher__btn[data-view='isles']"));
    await until(() => viewPage()?.dataset.contributorsView === "isles");
    const flyIsle = document.querySelector<HTMLElement>(".contrib-isle[data-isle-id='flyl1u']");
    if (flyIsle) await click(flyIsle);
    check(
      viewPage()?.dataset.contributorsView === "isles"
        && localStorage.getItem(CONTRIBUTORS_VIEW_STORAGE_KEY) === "isles",
      "Returning to Floating Isles leaves the page in a stable persisted state",
    );

    document.documentElement.dataset.testResult = "passed";
  }
} catch (error) {
  document.documentElement.dataset.testResult = "failed";
  messages.push(`FAIL ${String(error)}`);
  console.error(error);
} finally {
  if (!showMode) {
    document.getElementById("results")!.textContent = messages.join("\n");
  }
}
