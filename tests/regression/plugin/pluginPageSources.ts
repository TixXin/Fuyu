import { act } from "react";
import type { TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import { TEAM, market } from "./pluginPageMocks";

interface SourcesCheckTools {
  check: (condition: unknown, message: string) => void;
  click: (element: Element | null | undefined) => Promise<void>;
  settle: (ms?: number) => Promise<void>;
  within: (key: string, selector: string) => HTMLElement | null;
  text: (typeof TRANSLATIONS)["en"]["settings"]["pluginHost"]["marketPage"]["sources"];
}

const fill = (input: HTMLInputElement, value: string) => act(async () => {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
});

export async function checkSources({ check, click, settle, within, text }: SourcesCheckTools) {
  const box = () => document.querySelector<HTMLElement>("[data-sources-dialog]");
  const inputs = () => [...(box()?.querySelectorAll<HTMLInputElement>(".settings-input") ?? [])];
  const button = (action: string) => box()?.querySelector<HTMLButtonElement>(`[data-action='${action}']`) ?? null;
  await click(within("normal", ".gallery__head .plugin-menu > button"));
  await click(within("normal", ".gallery__head [data-menu-item='team-sources']"));
  await settle();
  check(box()?.dataset.sourcesDialog === "list" && box()?.querySelector("[data-source='official']") && !box()?.querySelector("[data-source='official'] [data-action='source-remove']"), "Team sources: the dialog lists the official market first, and it cannot be removed");

  await click(button("source-add-open"));
  const [name, url, key] = inputs();
  check(inputs().length === 5 && button("source-inspect")?.disabled === true, "Adding asks for a name, an index address and a key, plus an optional revocation pair, and waits until the three are filled");
  await fill(name, "Acme");
  await fill(url, "http://acme.example/index.v3.json");
  await fill(key, "k".repeat(43));
  await click(button("source-inspect"));
  await settle();
  check(box()?.querySelector("[data-source-error]")?.textContent === text.errors["source-insecure"] && !box()?.querySelector("[data-source-fingerprint]"), "An http address is refused with its own message and nothing moves on");

  await fill(url, "https://acme.example/index.v3.json");
  await click(button("source-inspect"));
  await settle();
  check(box()?.querySelector("[data-source-fingerprint]")?.textContent === TEAM.fingerprint && button("source-add")?.disabled === true && !market.calls.some((call) => call.startsWith("addSource:")), "The key's fingerprint is shown, and the add button stays off until it is ticked as checked");
  await click(box()?.querySelector("[data-source-confirm]"));
  await click(button("source-add"));
  await settle();
  check(market.calls.includes(`addSource:Acme:${TEAM.keyId}`), "Ticking it and adding sends the confirmed key id with the source");
  const added = box()?.querySelector<HTMLElement>(`[data-source='${TEAM.id}']`);
  check(box()?.dataset.sourcesDialog === "list" && added?.textContent!.includes("Acme") && added.textContent!.includes(text.ignoredOfficial("@fuyu/weather")), "The new source shows in the list and says which names it was not allowed to take");

  await click(added?.querySelector("[data-action='source-remove']"));
  check(box()?.querySelector(`[data-sources-remove='${TEAM.id}']`), "Removing asks first");
  await click(button("source-remove-confirm"));
  await settle();
  check(market.calls.includes(`removeSource:${TEAM.id}`) && !box()?.querySelector(`[data-source='${TEAM.id}']`), "Confirming removes the source from the list");
  await click(box()?.querySelector(".plugin-dialog__foot .plugin-btn:last-child"));
  await settle();
  check(!box(), "The dialog closes");
}
