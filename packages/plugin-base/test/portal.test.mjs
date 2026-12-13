import assert from "node:assert/strict";
import { test } from "node:test";
import { act, createElement as h } from "react";
import { createPortal } from "react-dom";
import { FuyuPortal, installPortal } from "../src/client/ui/portal.mjs";
import { installDom, loadReactDomClient } from "../src/testing/dom.mjs";

const flush = () => new Promise((resolve) => setTimeout(resolve, 20));

async function mountIn(stageClass, { overlayRoot = false, dataTheme = null, slotStyle = {}, pluginCss = "" } = {}) {
  globalThis.IS_REACT_ACT_ENVIRONMENT = true;
  await installDom();
  const { createRoot } = await loadReactDomClient();
  installPortal(createPortal);
  let styleEl = null;
  if (pluginCss) {
    styleEl = document.createElement("style");
    styleEl.setAttribute("data-fuyu-plugin", "@demo/p");
    styleEl.textContent = pluginCss;
    document.head.append(styleEl);
  }
  const stage = document.createElement("main");
  stage.className = stageClass;
  if (overlayRoot) stage.setAttribute("data-fuyu-overlay-root", "");
  if (dataTheme) stage.setAttribute("data-theme", dataTheme);
  const slot = document.createElement("div");
  slot.className = "plugin-slot";
  slot.setAttribute("data-slot", "island.page/v1");
  slot.setAttribute("data-plugin", "@demo/p");
  for (const [key, value] of Object.entries(slotStyle)) slot.style.setProperty(key, value);
  stage.append(slot);
  document.body.append(stage);

  const root = createRoot(slot);
  await act(async () => {
    root.render(h(FuyuPortal, null, h("div", { className: "my-menu-item" }, "Item")));
  });
  await flush();
  let cleaned = false;
  return {
    stage,
    slot,
    cleanup: async () => {
      if (cleaned) return;
      cleaned = true;
      await act(async () => {
        root.unmount();
      });
      stage.remove();
      styleEl?.remove();
      installPortal(null);
    },
  };
}

test("FuyuPortal preserves .island-light ancestor matching and plugin custom CSS vars across island, settings, side-dock and plugin-window", async (t) => {
  for (const stageClass of [
    "stage island-light",
    "settings-stage island-light",
    "side-dock-root island-light",
    "plugin-window-stage island-light",
  ]) {
    const mounted = await mountIn(stageClass, {
      slotStyle: { "--fuyu-plugin-text": "rgb(24, 24, 30)", "--my-accent": "rgb(12, 120, 210)" },
      pluginCss: '.plugin-slot[data-plugin="@demo/p"] { --my-surface: rgb(250, 250, 252); }',
    });
    t.after(() => mounted.cleanup());
    const item = document.body.querySelector(".my-menu-item");
    assert.ok(item, `${stageClass}: item rendered in portal`);
    assert.equal(item.matches('.island-light :where(.plugin-slot)[data-plugin="@demo/p"] .my-menu-item'), true, `${stageClass}: matches scoped .island-light rule`);
    const portalHost = item.closest(".plugin-slot.fuyu-ui-portal");
    assert.ok(portalHost);
    assert.equal(portalHost.matches(':is(.island-light, [data-theme="light"]) .plugin-slot'), true, `${stageClass}: matches tokens.css light rule`);
    assert.equal(portalHost.style.getPropertyValue("--fuyu-plugin-text"), "rgb(24, 24, 30)");
    assert.equal(portalHost.style.getPropertyValue("--my-accent"), "rgb(12, 120, 210)");
    assert.equal(portalHost.style.getPropertyValue("--my-surface"), "rgb(250, 250, 252)");
    const wrapper = portalHost.parentElement;
    assert.equal(wrapper?.style.display, "contents");
    await mounted.cleanup();
  }
});

test("FuyuPortal reacts to dynamic light/dark class toggles via MutationObserver", async (t) => {
  const mounted = await mountIn("stage island-light", {
    slotStyle: { "--my-accent": "rgb(1, 2, 3)" },
  });
  t.after(() => mounted.cleanup());
  const item = () => document.body.querySelector(".my-menu-item");
  assert.equal(item().matches('.island-light :where(.plugin-slot)[data-plugin="@demo/p"] .my-menu-item'), true);

  await act(async () => {
    mounted.stage.classList.remove("island-light");
    mounted.slot.style.setProperty("--my-accent", "rgb(9, 8, 7)");
    await flush();
  });
  assert.equal(item().matches('.island-light :where(.plugin-slot)[data-plugin="@demo/p"] .my-menu-item'), false);
  assert.equal(item().closest(".plugin-slot.fuyu-ui-portal").style.getPropertyValue("--my-accent"), "rgb(9, 8, 7)");

  await act(async () => {
    mounted.stage.classList.add("island-light");
    await flush();
  });
  assert.equal(item().matches('.island-light :where(.plugin-slot)[data-plugin="@demo/p"] .my-menu-item'), true);
});

test("FuyuPortal does not duplicate theme wrapper when [data-fuyu-overlay-root] already carries .island-light", async (t) => {
  const mounted = await mountIn("desktop-widgets-root island-light", { overlayRoot: true });
  t.after(() => mounted.cleanup());
  const item = document.body.querySelector(".my-menu-item");
  assert.ok(item);
  assert.equal(item.matches('.island-light :where(.plugin-slot)[data-plugin="@demo/p"] .my-menu-item'), true);
  assert.equal(document.querySelector(".fuyu-ui-portal-theme"), null);
});
