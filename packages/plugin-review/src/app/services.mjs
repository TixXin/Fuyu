import * as catalog from "@fuyu/plugin-services";

export const APP_SERVICES = Object.values(catalog).filter((value) => catalog.isServiceDefinition(value));
