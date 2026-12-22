import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { test } from "node:test";

const activity = { shown: null, wanted: false };
const alerts = [];
globalThis.__fuyuGuard = {
  alerts,
  native: {
    async setScreenSecure(on) {
      activity.wanted = on;
      if (!activity.shown) throw new Error("The current activity is no longer available");
      activity.shown.secure = on;
    },
  },
};

const STUBS = {
  react: `
    const same = (a, b) => a && b && a.length === b.length && a.every((item, i) => Object.is(item, b[i]));
    let slots = [], at = 0, pending = [], redraw = () => undefined;
    const slot = (init) => (slots[at++] ??= init());
    const effect = (run, deps) => { const s = slot(() => ({})); if (!same(s.deps, deps)) { s.deps = deps; pending.push(() => { s.stop?.(); s.stop = run(); }); } };
    export const useEffect = effect;
    export const useLayoutEffect = effect;
    export const useEffectEvent = (fn) => { const s = slot(() => { const own = { fn }; own.call = (...args) => own.fn(...args); return own; }); s.fn = fn; return s.call; };
    export const useSyncExternalStore = (subscribe, read) => { effect(() => subscribe(() => redraw()), [subscribe]); return read(); };
    export function mount(component) {
      let value, busy = false, again = false;
      const draw = () => {
        if (busy) { again = true; return; }
        busy = true;
        do { again = false; at = 0; pending = []; value = component(); for (const run of pending) run(); } while (again);
        busy = false;
      };
      slots = []; redraw = draw; draw();
      return { draw, get value() { return value; }, unmount() { redraw = () => undefined; for (const s of slots) s.stop?.(); } };
    }`,
  expo: "export const requireOptionalNativeModule = () => globalThis.__fuyuGuard.native;",
  "expo-router": "export const useIsFocused = () => true;",
  "react-native": 'export const Platform = { OS: "android" }; export const Alert = { alert: (title, body) => globalThis.__fuyuGuard.alerts.push(body) };',
  "../core/useConnection.ts": "export const useConnection = () => ({ demo: false });",
  "../core/storedChoice.ts": 'export const storedChoice = () => ({ get: () => "on", subscribe: () => () => undefined });',
  "../i18n/useText.ts": "const t = (key) => key; export const useText = () => t;",
};
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (Object.hasOwn(STUBS, specifier)) return { url: `fuyu-guard-stub:${specifier}`, shortCircuit: true };
    return nextResolve(specifier, context);
  },
  load(url, context, nextLoad) {
    if (url.startsWith("fuyu-guard-stub:")) return { format: "module", source: STUBS[url.slice("fuyu-guard-stub:".length)], shortCircuit: true };
    return nextLoad(url, context);
  },
});
const { mount } = await import("react");
const { useScreenGuard } = await import("../../../src/mobile/src/ui/useScreenGuard.ts");
const settle = () => new Promise((resolve) => setImmediate(resolve));

for (const alwaysSensitive of [false, true]) {
  test(`a sheet that cannot be covered is taken back, says so on every tap and does not pop up later (${alwaysSensitive ? "sensitive page" : "plain page"})`, async (t) => {
    activity.shown = null;
    alerts.length = 0;
    let open = false;
    let page = null;
    page = mount(() => {
      const guarded = useScreenGuard(alwaysSensitive || open, open, () => {
        open = false;
        page?.draw();
      });
      return open && guarded;
    });
    t.after(async () => {
      page.unmount();
      await settle();
    });
    const tap = async () => {
      open = true;
      page.draw();
      await settle();
    };
    await settle();
    for (const count of [1, 2]) {
      await tap();
      assert.equal(alerts.length, count);
      assert.equal(open, false);
      assert.equal(page.value, false);
    }
    activity.shown = { secure: activity.wanted };
    await new Promise((resolve) => setTimeout(resolve, 1100));
    assert.equal(page.value, false);
    await tap();
    assert.equal(alerts.length, 2);
    assert.equal(page.value, true);
    assert.equal(activity.shown.secure, true);
  });
}

test("the Android module reports a missing window instead of returning quietly, and covers the window again when it comes back", () => {
  const source = readFileSync(new URL("../../../src/mobile/modules/fuyu-push/android/src/main/java/expo/modules/fuyupush/FuyuPushModule.kt", import.meta.url), "utf8");
  const block = (start) => source.slice(source.indexOf(start)).split("\n    }")[0];
  assert.match(block('AsyncFunction("setScreenSecure")'), /screenSecure = on\s+applyScreenSecure\(liveActivity\(\) \?: throw Exceptions\.MissingActivity\(\)\)/);
  assert.match(block("OnActivityEntersForeground"), /applyScreenSecure\(/);
  assert.doesNotMatch(source, /currentActivity \?: return/);
});
