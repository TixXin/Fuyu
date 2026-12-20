import type { TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import { splitLead } from "../../../src/desktop/ui/utils/splitLead";

interface ShellOpenCheckTools {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  within: (key: string, selector: string) => HTMLElement | null;
  text: (typeof TRANSLATIONS)["en"]["settings"]["pluginHost"]["shellOpen"];
}

function readFootnoteMetrics(node: HTMLElement) {
  const style = getComputedStyle(node);
  const parent = node.parentElement ? getComputedStyle(node.parentElement) : null;
  return {
    fontSize: style.fontSize,
    color: style.color,
    lineHeight: style.lineHeight,
    paddingLeft: parent?.paddingLeft ?? "",
    paddingRight: parent?.paddingRight ?? "",
  };
}

export async function checkShellOpen({ check, click, within, text }: ShellOpenCheckTools) {
  const unsupportedStage = within("shellUnsupported", ".plugin-page")!;
  const groups = [...unsupportedStage.querySelectorAll<HTMLElement>(".settings-group")];
  const group = groups.find((node) => node.querySelector(".settings-group__title")?.textContent === text.heading);
  const footer = group?.querySelector<HTMLElement>(".settings-group__footer") ?? null;
  const footnote = group?.querySelector<HTMLElement>(".settings-footnote") ?? null;

  check(Boolean(group && footer && footnote && footer.contains(footnote)), "Shell open unsupported: renders footnote inside settings-group__footer");
  check(Boolean(group && !group.querySelector(".settings-group__card")), "Shell open unsupported: omits empty settings-group__card");

  const refHost = document.createElement("section");
  refHost.className = "settings-group";
  refHost.innerHTML = `<div class="settings-group__footer"><p class="settings-footnote">ref</p></div>`;
  unsupportedStage.append(refHost);
  const refFootnote = refHost.querySelector<HTMLElement>(".settings-footnote")!;
  const prevSkin = document.documentElement.dataset.skin;
  try {
    delete document.documentElement.dataset.skin;
    const actualDefault = readFootnoteMetrics(footnote!);
    const refDefault = readFootnoteMetrics(refFootnote);
    check(
      actualDefault.fontSize === refDefault.fontSize
        && actualDefault.color === refDefault.color
        && actualDefault.lineHeight === refDefault.lineHeight
        && actualDefault.paddingLeft === refDefault.paddingLeft
        && actualDefault.paddingRight === refDefault.paddingRight,
      `Shell open unsupported (default skin): footnote matches standard settings footer (${actualDefault.fontSize} vs ${refDefault.fontSize})`,
    );

    document.documentElement.dataset.skin = "onyx";
    const actualOnyx = readFootnoteMetrics(footnote!);
    const refOnyx = readFootnoteMetrics(refFootnote);
    check(
      actualOnyx.fontSize === refOnyx.fontSize
        && actualOnyx.color === refOnyx.color
        && actualOnyx.lineHeight === refOnyx.lineHeight
        && actualOnyx.paddingLeft === refOnyx.paddingLeft
        && actualOnyx.paddingRight === refOnyx.paddingRight,
      `Shell open unsupported (onyx skin): footnote matches standard settings footer (${actualOnyx.fontSize} vs ${refOnyx.fontSize})`,
    );
  } finally {
    if (prevSkin === undefined) delete document.documentElement.dataset.skin;
    else document.documentElement.dataset.skin = prevSkin;
    refHost.remove();
  }

  const toggle = footnote?.querySelector<HTMLButtonElement>(".settings-footnote__toggle");
  const [lead, rest] = splitLead(text.unsupported);
  if (toggle) {
    await click(toggle);
    check(toggle.getAttribute("aria-expanded") === "true" && Boolean(footnote?.textContent?.includes(lead) && footnote?.textContent?.includes(rest)), "Shell open unsupported: learn more expands full copy");
    await click(toggle);
    check(toggle.getAttribute("aria-expanded") === "false", "Shell open unsupported: toggle collapses back");
  }
  check(Boolean(footnote && footnote.scrollWidth <= footnote.clientWidth + 1), "Shell open unsupported: footnote does not overflow horizontally");

  check(Boolean(within("normal", ".settings-group input[role='switch']")) && !within("normal", ".settings-group .settings-footnote"), "Shell open supported: keeps the toggle row");
}
