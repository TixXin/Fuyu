import assert from "node:assert/strict";
import test from "node:test";

const saved = new Map();
globalThis.window = Object.assign(new EventTarget(), {
  localStorage: {
    getItem: (key) => saved.get(key) ?? null,
    setItem: (key, value) => saved.set(key, String(value)),
    removeItem: (key) => saved.delete(key),
  },
});

const { commitLauncher, currentLauncher } = await import("../../../src/desktop/ui/features/system-widgets/launcherStore.ts");
const { QUICK_LAUNCH_KEY, readLauncher, writeLauncher } = await import("../../../src/desktop/ui/features/system-widgets/storage.ts");
const { withApp } = await import("../../../src/desktop/ui/features/system-widgets/launcherItems.ts");

function savedByAnotherWindow(items) {
  writeLauncher(items);
  window.dispatchEvent(Object.assign(new Event("storage"), { key: QUICK_LAUNCH_KEY }));
}

test("a change saved by another window while no widget is on screen survives the next change here", () => {
  commitLauncher(withApp(currentLauncher(), "/Applications/First.app", "First"));
  savedByAnotherWindow(withApp(readLauncher(), "/Applications/Second.app", "Second"));

  commitLauncher(withApp(currentLauncher(), "/Applications/Third.app", "Third"));

  const paths = readLauncher().map((item) => item.path).filter(Boolean);
  assert.deepEqual(paths, ["/Applications/First.app", "/Applications/Second.app", "/Applications/Third.app"]);
});
