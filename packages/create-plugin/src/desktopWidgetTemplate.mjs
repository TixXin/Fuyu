import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const TEMPLATE_DIR = fileURLToPath(new URL("../template-desktop-widget", import.meta.url));
const ISLAND_TEMPLATE = readFileSync(join(TEMPLATE_DIR, "island.tsx.tmpl"), "utf8");
const STYLES_TEMPLATE = readFileSync(join(TEMPLATE_DIR, "styles.css.tmpl"), "utf8");

export const DESKTOP_WIDGET_SLOTS = Object.freeze(["desktop.widget/v1"]);
export const DESKTOP_WIDGET_OPTIONAL_SERVICES = Object.freeze(["fuyu.weather/v1"]);

export function desktopWidgetSource(options) {
  const servicesPkg = options.checkout === null ? "fuyu-plugin/services" : "@fuyu/plugin-services";
  return ISLAND_TEMPLATE
    .replaceAll("__SERVICES_PKG__", servicesPkg)
    .replaceAll("__CSS__", options.css)
    .replaceAll("__NAME__", options.name)
    .replaceAll("__LABEL_ZH__", JSON.stringify(options.displayName["zh-CN"]))
    .replaceAll("__LABEL_EN__", JSON.stringify(options.displayName.en));
}

export function desktopWidgetStyles(options) {
  return STYLES_TEMPLATE.replaceAll("__CSS__", options.css);
}
