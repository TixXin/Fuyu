import { LayoutGrid, List, type LucideIcon } from "lucide-react";
import { RowMenu, type RowMenuItem } from "../../components/list/RowMenu";
import { ViewPillContent } from "../../components/list/ViewPill";
import { useTranslation } from "../../i18n";
import { SHELF_LAYOUTS, type ShelfLayout } from "./storage";

const LAYOUT_ICONS: Record<ShelfLayout, LucideIcon> = {
  list: List,
  grid: LayoutGrid,
};

export function FileShelfLayoutMenu({ layout, onLayout }: { layout: ShelfLayout; onLayout: (next: ShelfLayout) => void }) {
  const text = useTranslation().fileShelf;
  const Icon = LAYOUT_ICONS[layout];
  const items: RowMenuItem[] = SHELF_LAYOUTS.map((id) => {
    const ItemIcon = LAYOUT_ICONS[id];
    return {
      key: id,
      label: text.layouts[id],
      icon: <ItemIcon size={14} strokeWidth={1.8} aria-hidden="true" />,
      selected: id === layout,
      onSelect: () => onLayout(id),
    };
  });
  return (
    <RowMenu label={text.layoutButton(text.layouts[layout])} items={items} selection="radio" buttonClassName="island-view-pill shelf-layout-pill">
      <ViewPillContent icon={<Icon size={12} strokeWidth={1.9} aria-hidden="true" />} label={text.layouts[layout]} />
    </RowMenu>
  );
}
