import { createRequire } from "node:module";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const PAGE = '<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"></head><body></body></html>';
let installed = null;

async function importFrom(name, roots) {
  for (const root of roots) {
    try {
      const file = createRequire(join(root, "package.json")).resolve(name);
      return await import(pathToFileURL(file).href);
    } catch {}
  }
  return await import(name);
}

async function loadJsdom() {
  try {
    return await importFrom("jsdom", [process.cwd(), import.meta.dirname]);
  } catch (cause) {
    throw new Error("renderSlot needs jsdom to draw the component; install it in the plugin project: npm install --save-dev jsdom", { cause });
  }
}

export async function loadReactDomClient() {
  try {
    return await importFrom("react-dom/client", [import.meta.dirname, process.cwd()]);
  } catch (cause) {
    throw new Error("renderSlot needs react-dom to draw the component; install it in the plugin project: npm install --save-dev react-dom", { cause });
  }
}

function expose(window) {
  for (const key of Object.getOwnPropertyNames(window)) {
    if (key.startsWith("_") || key in globalThis) continue;
    try {
      Object.defineProperty(globalThis, key, { configurable: true, enumerable: false, writable: true, value: window[key] });
    } catch {}
  }
  for (const key of ["window", "self"]) Object.defineProperty(globalThis, key, { configurable: true, writable: true, value: window });
  Object.defineProperty(globalThis, "document", { configurable: true, writable: true, value: window.document });
  Object.defineProperty(globalThis, "navigator", { configurable: true, writable: true, value: window.navigator });
}

export async function installDom() {
  if (installed) return installed;
  if (globalThis.window?.document && typeof globalThis.document?.createElement === "function") {
    installed = { window: globalThis.window, document: globalThis.document };
    return installed;
  }
  const { JSDOM } = await loadJsdom();
  const dom = new JSDOM(PAGE, { pretendToBeVisual: true, url: "http://localhost/" });
  expose(dom.window);
  installed = { window: dom.window, document: dom.window.document };
  return installed;
}
