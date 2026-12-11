import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { manifestSchema } from "../../plugin-manifest/src/index.mjs";

export const OUTPUT = fileURLToPath(new URL("../schemas/package.schema.json", import.meta.url));

export function editorSchema() {
  const { $schema: _version, title, required, properties } = manifestSchema();
  const { fuyu, engines, ...rest } = properties;
  return {
    $schema: "http://json-schema.org/draft-07/schema#",
    title,
    description: "Checks the fuyu section of a Fuyu plugin's package.json; other package.json files are left alone.",
    properties: { fuyu },
    if: { required: ["fuyu"] },
    then: { required, properties: { ...rest, engines } },
  };
}

export const render = () => `${JSON.stringify(editorSchema(), null, 2)}\n`;

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) writeFileSync(OUTPUT, render());
