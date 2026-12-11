const PANEL_WIDTHS = [820, 700, 664, 600, 480, 360];

const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));

function panelContentWidth() {
  const panel = document.querySelector<HTMLElement>(".editor-panel");
  if (!panel) return 0;
  const style = getComputedStyle(panel);
  return panel.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
}

function misfits() {
  const layout = document.querySelector<HTMLElement>(".position-layout");
  const card = layout?.closest<HTMLElement>(".settings-group__card");
  if (!layout || !card) return ["the position card is missing"];
  const right = card.getBoundingClientRect().right;
  return [...layout.querySelectorAll<HTMLElement>(".settings-row")].flatMap((row) => {
    const title = row.querySelector<HTMLElement>(".settings-row__title");
    const name = title?.textContent ?? "?";
    const spills = [...row.querySelectorAll<HTMLElement>("*")].some((node) => node.getBoundingClientRect().right > right + 0.5);
    const wraps = title ? title.getBoundingClientRect().height > parseFloat(getComputedStyle(title).lineHeight) * 1.5 : false;
    return [...(spills ? [`${name} spills past the card`] : []), ...(wraps ? [`${name} wraps`] : [])];
  });
}

export async function checkPositionRowsFit(check: (condition: unknown, message: string) => void) {
  const root = document.getElementById("root")!;
  const previous = root.getAttribute("style");
  const problems: string[] = [];
  const layouts = new Set<number>();
  try {
    for (const target of PANEL_WIDTHS) {
      root.style.width = "";
      await nextFrame();
      root.style.width = `${root.clientWidth - panelContentWidth() + target}px`;
      await nextFrame();
      layouts.add(getComputedStyle(document.querySelector(".position-layout")!).gridTemplateColumns.split(" ").length);
      problems.push(...misfits().map((problem) => `${Math.round(panelContentWidth())}px: ${problem}`));
    }
  } finally {
    if (previous === null) root.removeAttribute("style");
    else root.setAttribute("style", previous);
    await nextFrame();
  }
  check(
    problems.length === 0 && layouts.has(1) && layouts.has(2),
    problems.length ? `Position card rows misfit: ${problems.join("; ")}` : "From 360 to 820 px the position card keeps every row inside the card with one-line titles, side by side when wide and stacked when narrow",
  );
}
