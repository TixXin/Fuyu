import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const lucide = join(here, "../../../../../node_modules/lucide-react");
const icons = join(lucide, "dist/esm/icons");

const shape = ([tag, attributes]) =>
  `<${tag} ${Object.entries(attributes).filter(([name]) => name !== "key").map(([name, value]) => `${name}="${value}"`).join(" ")}/>`;

const files = readdirSync(icons).filter((file) => file.endsWith(".mjs") && file !== "index.mjs");
const modules = await Promise.all(files.map((file) => import(pathToFileURL(join(icons, file)))));
const drawn = new Map(modules.filter((module) => module.__iconNode).map((module) => [module.default, module.__iconNode.map(shape).join("")]));
const lines = files.map((file, index) => `${file.slice(0, -4)}\t${drawn.get(modules[index].default)}`);
if (lines.some((line) => line.endsWith("\tundefined"))) throw new Error("an icon has no shapes");
lines.sort((a, b) => (a.split("\t")[0] < b.split("\t")[0] ? -1 : 1));
writeFileSync(join(here, "lucide.tsv"), `${lines.join("\n")}\n`);
writeFileSync(join(here, "LICENSE-lucide"), readFileSync(join(lucide, "LICENSE"), "utf8").replaceAll("\r\n", "\n"));
console.log(`${lines.length} icons`);
