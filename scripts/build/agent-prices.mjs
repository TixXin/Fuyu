import { writeFileSync } from "node:fs";

const SOURCE = "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
const TARGET = new URL("../../src/desktop/tauri/crates/fuyu-kernel/src/agent_status/cost/prices.json", import.meta.url);
const NAME = /^(claude-|gpt-|o\d|codex-)/;
const FIELDS = ["input_cost_per_token", "output_cost_per_token", "cache_creation_input_token_cost", "cache_creation_input_token_cost_above_1hr", "cache_read_input_token_cost"];

const response = await fetch(SOURCE);
if (!response.ok) throw new Error(`LiteLLM answered HTTP ${response.status}`);
const all = await response.json();
const kept = {};
for (const name of Object.keys(all).sort()) {
  const entry = all[name];
  if (name.includes("/") || !NAME.test(name) || typeof entry?.input_cost_per_token !== "number") continue;
  const price = Object.fromEntries(FIELDS.filter((field) => typeof entry[field] === "number").map((field) => [field, entry[field]]));
  const fast = entry.provider_specific_entry?.fast;
  if (typeof fast === "number") price.provider_specific_entry = { fast };
  kept[name] = price;
}
writeFileSync(TARGET, `${JSON.stringify(kept, null, 1)}\n`);
console.log(`Wrote ${Object.keys(kept).length} model prices to ${TARGET.pathname}`);
