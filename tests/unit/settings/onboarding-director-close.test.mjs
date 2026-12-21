import assert from "node:assert/strict";
import test from "node:test";
import {
  restoreSavedAnchor,
  runDirectorScene,
} from "../../../src/desktop/ui/windows/onboarding/directorDispatch.ts";
import { ALL_DIRECTOR_SCENES } from "../../../src/desktop/ui/windows/onboarding/directorScenes.ts";
import {
  ONBOARDING_DIRECTOR_STORAGE_KEY,
  parseDirectorCommand,
  sendIslandDirectorCommand,
} from "../../../src/desktop/ui/windows/onboarding/storage.ts";
import { ISLAND_POSITION_RESET_STORAGE_KEY } from "../../../src/desktop/ui/windows/settings/storage.ts";

function createState() {
  return {
    prepTimer: 0,
    expectedExpanded: null,
    lastCommandAt: 0,
    lastKind: "collapsed",
    virtualDocked: false,
    savedAnchor: null,
    savedSideDocks: null,
    wingsPreviewOpen: false,
    noticeSeq: 0,
  };
}

function sceneById(id) {
  const found = ALL_DIRECTOR_SCENES.find((scene) => scene.id === id);
  assert.ok(found, `missing director scene: ${id}`);
  return found;
}

function withMockWindow(onSetItem, run) {
  const previous = Object.getOwnPropertyDescriptor(globalThis, "window");
  const storage = new Map();
  const timers = new Map();
  let nextTimerId = 1;

  const mockWindow = {
    __TAURI_INTERNALS__: {
      invoke: async () => undefined,
    },
    localStorage: {
      getItem: (key) => storage.get(key) ?? null,
      setItem: (key, value) => {
        const text = String(value);
        storage.set(key, text);
        onSetItem?.(key, text);
      },
      removeItem: (key) => {
        storage.delete(key);
      },
    },
    setTimeout: (fn, delay) => {
      const id = nextTimerId++;
      timers.set(id, { fn, delay });
      return id;
    },
    clearTimeout: (id) => {
      timers.delete(id);
    },
  };

  const flushTimers = () => {
    for (const [id, entry] of [...timers.entries()]) {
      timers.delete(id);
      entry.fn();
    }
  };

  Object.defineProperty(globalThis, "window", {
    configurable: true,
    value: mockWindow,
  });
  try {
    run({ storage, timers, flushTimers });
  } finally {
    if (previous) Object.defineProperty(globalThis, "window", previous);
    else delete globalThis.window;
  }
}

test("restoreSavedAnchor cancels any pending director prepTimer so closing onboarding never re-tucks the island", () => {
  const dispatchedActions = [];
  withMockWindow(
    (key, value) => {
      if (key === ONBOARDING_DIRECTOR_STORAGE_KEY) {
        const cmd = parseDirectorCommand(value);
        if (cmd) dispatchedActions.push(cmd.action);
      }
    },
    ({ flushTimers }) => {
      const state = createState();
      const env = {
        islandForm: "auto",
        edge: "top",
        taskbarDocked: false,
        onSetIslandForm: (next) => {
          env.islandForm = next;
        },
        notifyTitle: "Hi",
        notifyBody: "Welcome",
        t: {},
      };

      runDirectorScene(sceneById("formNotch"), state, () => env, () => undefined);
      runDirectorScene(sceneById("dockRight"), state, () => env, () => undefined);
      runDirectorScene(sceneById("tuck"), state, () => env, () => undefined);
      assert.notEqual(state.prepTimer, 0);

      restoreSavedAnchor(state, env, false);
      sendIslandDirectorCommand({ action: "collapse" });
      flushTimers();

      assert.equal(state.prepTimer, 0);
      assert.equal(env.islandForm, "auto");
      assert.equal(dispatchedActions.at(-1), "collapse");
      assert.equal(dispatchedActions.includes("tuck"), false);
    },
  );
});

test("restoreSavedAnchor restores saved islandForm before emitting fuyu-position-reset", () => {
  const sequence = [];
  let persistedForm = "notch";

  withMockWindow(
    (key) => {
      if (key === ISLAND_POSITION_RESET_STORAGE_KEY) {
        sequence.push(`reset:${persistedForm}`);
      }
    },
    () => {
      const state = createState();
      state.virtualDocked = true;
      state.savedAnchor = {
        islandForm: "auto",
        edge: "top",
        taskbarDocked: false,
      };
      const env = {
        islandForm: "notch",
        edge: "right",
        taskbarDocked: false,
        onSetIslandForm: (next) => {
          persistedForm = next;
          env.islandForm = next;
          sequence.push(`form:${next}`);
        },
        notifyTitle: "Hi",
        notifyBody: "Welcome",
        t: {},
      };

      const restored = restoreSavedAnchor(state, env, false);
      assert.equal(restored, true);
      assert.deepEqual(sequence, ["form:auto", "reset:auto"]);
    },
  );
});
