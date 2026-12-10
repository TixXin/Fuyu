import type { SettingsPluginMarketText } from "../../../src/desktop/ui/i18n/sections/settings/pluginMarket";

export function checkUnifiedCardLayout(
  stage: ParentNode,
  check: (condition: unknown, message: string) => void,
) {
  const cardNodes = [...stage.querySelectorAll<HTMLElement>("[data-market-section='fresh'] .market-card")];
  check(cardNodes.length > 0, "Curated browse lists cards to check uniform layout");
  const iconSizes = cardNodes.map((node) => {
    const box = node.querySelector<HTMLElement>(".market-card__head .plugin-icon")?.getBoundingClientRect();
    return box ? `${Math.round(box.width)}x${Math.round(box.height)}` : "missing";
  });
  check(
    iconSizes.every((size) => size === "40x40"),
    `Every market card icon sits in a uniform 40x40 frame (got ${iconSizes.join(", ")})`,
  );
  check(
    cardNodes.every((node) => {
      const desc = node.querySelector<HTMLElement>(".market-card__desc");
      const tags = node.querySelector<HTMLElement>("[data-market-tags]");
      const sub = node.querySelector<HTMLElement>(".market-card__sub");
      return Boolean(desc && tags && sub && tags.querySelector("[data-market-tag='category']"));
    }),
    "Every market card keeps a uniform subtitle, two-line description slot, and structured footer tag strip",
  );
}

export function checkDetailLead(
  modalNode: HTMLElement,
  text: SettingsPluginMarketText,
  check: (condition: unknown, message: string) => void,
) {
  const lead = modalNode.querySelector<HTMLElement>("[data-market-detail-lead]");
  const sourceTag = modalNode.querySelector<HTMLElement>("[data-detail-tag='source']");
  const categoryTag = modalNode.querySelector<HTMLElement>("[data-detail-tag='category']");
  const networkTag = modalNode.querySelector<HTMLElement>("[data-detail-tag='network']");
  check(
    Boolean(lead && lead.querySelector(".market-detail__summary")?.textContent?.trim() && sourceTag?.textContent === text.detail.official && categoryTag && networkTag?.textContent === text.card.network),
    "The detail header leads with a uniform summary and structured source, category, and network tags",
  );
}
