import { cityLabel, type WorldCity } from "./model.ts";

export const WIDGET_ROW_HEIGHT = 40;
export const WIDGET_MAX_ROWS = 6;

export type WidgetRow = { key: string; label: string; timeZone: string; local: boolean };

export function widgetRowLimit(height: number): number {
  return Math.min(WIDGET_MAX_ROWS, Math.max(1, Math.floor(height / WIDGET_ROW_HEIGHT)));
}

export function widgetRows(
  cities: readonly WorldCity[],
  local: { show: boolean; label: string; timeZone: string },
  zh: boolean,
  height: number,
): WidgetRow[] {
  const rows: WidgetRow[] = cities.map((city) => ({ key: city.id, label: cityLabel(city, zh), timeZone: city.timeZone, local: false }));
  if (local.show) rows.unshift({ key: "local", label: local.label, timeZone: local.timeZone, local: true });
  return rows.slice(0, widgetRowLimit(height));
}
