import { KEY_BINDING, pressKeys } from "./keys.mjs";

const ANSWER_MS = 150_000;
export const PIPE_STDIO = ["ignore", "ignore", "pipe", "pipe", "pipe"];

export function splitFrames(buffer) {
  const parts = buffer.split("\0");
  return { frames: parts.slice(0, -1), rest: parts[parts.length - 1] };
}

function openPipe(browser, browserLog) {
  const [, , , toBrowser, fromBrowser] = browser.stdio;
  let id = 0;
  let buffer = "";
  let closed = null;
  const pending = new Map();
  const listeners = new Set();
  const fail = (why) => {
    if (closed) return;
    closed = `${why} Browser output:\n${browserLog().trim() || "(none)"}`;
    for (const { reject } of pending.values()) reject(new Error(closed));
    pending.clear();
  };
  fromBrowser.setEncoding("utf8");
  fromBrowser.on("data", (chunk) => {
    const { frames, rest } = splitFrames(buffer + chunk);
    buffer = rest;
    for (const frame of frames) {
      const message = JSON.parse(frame);
      if (message.id && pending.has(message.id)) {
        pending.get(message.id).resolve(message.result ?? {});
        pending.delete(message.id);
      }
      for (const listener of listeners) listener(message);
    }
  });
  fromBrowser.on("close", () => fail("The browser closed its DevTools pipe."));
  fromBrowser.on("error", () => fail("The browser's DevTools pipe failed."));
  toBrowser.on("error", () => fail("The browser's DevTools pipe failed."));
  browser.on("exit", (code, signal) => fail(`The browser exited (${signal ?? `code ${code}`}).`));
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    if (closed) { reject(new Error(closed)); return; }
    const next = ++id;
    const timer = setTimeout(() => {
      pending.delete(next);
      reject(new Error(`The browser did not answer ${method} within ${ANSWER_MS / 1000}s.`));
    }, ANSWER_MS);
    const settle = (finish) => (value) => { clearTimeout(timer); finish(value); };
    pending.set(next, { resolve: settle(resolve), reject: settle(reject) });
    toBrowser.write(`${JSON.stringify({ id: next, method, params, sessionId })}\0`);
  });
  return { send, listeners, fail, close: () => toBrowser.end() };
}

export async function connect(browser, browserLog, startMs) {
  const pipe = openPipe(browser, browserLog);
  const timer = setTimeout(() => pipe.fail(`The browser did not start: no page within ${startMs / 1000}s.`), startMs);
  let defaultSessionId;
  try {
    let page;
    while (!page) {
      const { targetInfos = [] } = await pipe.send("Target.getTargets");
      page = targetInfos.find((target) => target.type === "page");
      if (!page) await new Promise((resolve) => setTimeout(resolve, 250));
    }
    ({ sessionId: defaultSessionId } = await pipe.send("Target.attachToTarget", { targetId: page.targetId, flatten: true }));
  } finally {
    clearTimeout(timer);
  }
  let activeSessionId = defaultSessionId;
  let activeContextId = null;
  const pageSetups = [];
  const errors = [];
  const send = (method, params = {}) => pipe.send(method, params, activeSessionId);
  pipe.listeners.add((message) => {
    if (message.sessionId !== activeSessionId || message.method !== "Runtime.exceptionThrown") return;
    errors.push(message.params.exceptionDetails.exception?.description ?? message.params.exceptionDetails.text);
  });
  pipe.listeners.add((message) => {
    if (message.sessionId !== activeSessionId || message.method !== "Runtime.bindingCalled" || message.params.name !== KEY_BINDING) return;
    void pressKeys((method, params = {}) => pipe.send(method, params, message.sessionId), message.params.payload);
  });
  const configureTarget = async (targetSessionId) => {
    await pipe.send("Runtime.enable", {}, targetSessionId);
    await pipe.send("Runtime.addBinding", { name: KEY_BINDING }, targetSessionId);
    await pipe.send("Page.enable", {}, targetSessionId);
    await pipe.send("Emulation.setEmulatedMedia", {
      features: [{ name: "prefers-reduced-motion", value: process.env.REGRESSION_REDUCED_MOTION ?? "no-preference" }],
    }, targetSessionId);
  };
  await configureTarget(defaultSessionId);
  const session = {
    send,
    errors,
    onFreshPage(setup) {
      pageSetups.push(setup);
    },
    async freshPage() {
      if (activeContextId !== null) {
        const previous = activeContextId;
        activeContextId = null;
        activeSessionId = defaultSessionId;
        await pipe.send("Target.disposeBrowserContext", { browserContextId: previous });
      }
      const { browserContextId } = await pipe.send("Target.createBrowserContext", { disposeOnDetach: true });
      const { targetId } = await pipe.send("Target.createTarget", { url: "about:blank", browserContextId });
      const { sessionId } = await pipe.send("Target.attachToTarget", { targetId, flatten: true });
      activeContextId = browserContextId;
      activeSessionId = sessionId;
      errors.length = 0;
      await configureTarget(sessionId);
      for (const setup of pageSetups) await setup(session);
    },
    close() {
      if (activeContextId !== null) {
        const previous = activeContextId;
        activeContextId = null;
        void pipe.send("Target.disposeBrowserContext", { browserContextId: previous }).catch(() => {});
      }
      pipe.close();
    },
  };
  return session;
}
