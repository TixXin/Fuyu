import { act } from "react";

export async function checkPanelFadeSettings(check: (condition: unknown, message: string) => void) {
  const row = (title: string) =>
    [...document.querySelectorAll<HTMLElement>(".settings-row")].find(
      (item) => item.querySelector(".settings-row__title")?.textContent === title,
    );
  const stored = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as Record<string, unknown>;
  const choiceButton = (title: string, label: string) =>
    [...(row(title)?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((btn) => btn.textContent === label);
  const setRange = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;

  const fadeSwitch = () => row("开启面板渐隐")?.querySelector<HTMLElement>("[role='switch'], input");
  check(
    Boolean(fadeSwitch()) && !row("档位") && !document.querySelector(".panel-fade-preview"),
    "Panel fade starts off and hides its preview and detail rows",
  );

  await act(async () => {
    fadeSwitch()!.click();
  });
  check(
    stored().panelFade === true &&
      Boolean(document.querySelector(".panel-fade-preview__panel")) &&
      choiceButton("档位", "中")?.getAttribute("aria-pressed") === "true" &&
      Boolean(row("渐隐起点")) &&
      Boolean(row("渐隐终点")) &&
      Boolean(row("经典底部不透明度")) &&
      Boolean(row("液态玻璃底部不透明度")) &&
      Boolean(row("过渡曲线")) &&
      Boolean(row("渐隐方向")) &&
      Boolean(row("淡出底色")) &&
      Boolean(row("作用范围")),
    "Turning panel fade on reveals the live preview and all panel fade controls at the Medium preset",
  );

  await act(async () => {
    choiceButton("档位", "通透")!.click();
  });
  check(
    stored().panelFadeStart === 35 &&
      stored().panelFadeEnd === 90 &&
      stored().panelFadeFloor === 80 &&
      stored().panelFadeFloorGlass === 15 &&
      stored().panelFadeCurve === "easeOut",
    "Selecting the Airy preset writes its start, end, classic/glass floor and easeOut curve",
  );

  const floorSlider = row("经典底部不透明度")!.querySelector<HTMLInputElement>("input[type='range']")!;
  await act(async () => {
    setRange.call(floorSlider, "65");
    floorSlider.dispatchEvent(new Event("input", { bubbles: true }));
    floorSlider.dispatchEvent(new Event("change", { bubbles: true }));
  });
  const previewSampleBg = document.querySelector<HTMLElement>(".panel-fade-preview__panel")?.style.getPropertyValue("--panel-fade-sample-bg") ?? "";
  check(
    stored().panelFadeFloor === 65 &&
      choiceButton("档位", "自定义")?.getAttribute("aria-pressed") === "true" &&
      previewSampleBg.startsWith("linear-gradient("),
    "Dragging a fade slider marks strength as Custom and updates the live preview gradient",
  );

  await act(async () => {
    choiceButton("淡出底色", "自定义")!.click();
  });
  check(
    document.querySelectorAll(".panel-fade-swatch input[type='color']").length === 2,
    "Choosing custom fade tint reveals both dark and light colour pickers",
  );

  const panel = document.querySelector<HTMLElement>(".editor-panel")!;
  check(panel.scrollWidth <= panel.clientWidth, "Panel fade group fits without horizontal overflow");

  const fadeGroup = [...document.querySelectorAll<HTMLElement>(".settings-group")].find(
    (group) => group.querySelector(".settings-group__title")?.textContent === "面板渐隐",
  );
  const resetBtn = fadeGroup?.querySelector<HTMLButtonElement>(".settings-link-button");
  await act(async () => {
    resetBtn?.click();
  });
  check(
    stored().panelFadeStart === 45 &&
      stored().panelFadeFloor === 100 &&
      choiceButton("档位", "中")?.getAttribute("aria-pressed") === "true",
    "Restoring panel fade defaults resets parameters back to Medium",
  );

  await act(async () => {
    fadeSwitch()!.click();
  });
  check(stored().panelFade === false && !row("档位"), "Turning panel fade off hides its detail rows again");
}
