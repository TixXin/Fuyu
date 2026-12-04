import { readFileSync } from "node:fs";

export const APP_ENGINE = ">=0.3.11";
export const APP_LATEST_VERSION = JSON.parse(readFileSync(new URL("../../../../package.json", import.meta.url), "utf8")).version;
