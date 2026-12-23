import type { ComponentType } from "react";
import { createRoot } from "react-dom/client";
import type { Context } from "@fuyu/plugin-base";
import { DEFAULT_SETTINGS, METHODS, type PlaybackState, type TeleprompterSnapshot } from "../../../plugins/v3/official/teleprompter/src/model";
import apply from "../../../plugins/v3/official/teleprompter/src/window";

const script = { id: "talk", title: "Talk", body: Array.from({ length: 80 }, (_, line) => `Line ${line + 1}`).join("\n"), updatedAt: 1 };
const results = document.getElementById("results")!;
const messages: string[] = [];
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const check = (ok: boolean, text: string) => {
  if (!ok) throw new Error(text);
  messages.push(`PASS ${text}`);
};
const until = async (test: () => boolean, text: string) => {
  for (let round = 0; round < 100 && !test(); round += 1) await wait(30);
  check(test(), text);
};
const scroller = () => document.querySelector<HTMLElement>(".fuyu-prompter__scroll");
const share = () => {
  const el = scroller();
  return el ? el.scrollTop / (el.scrollHeight - el.clientHeight) : 0;
};

function startPlugin(instance: string, first: Partial<PlaybackState>, pauseOnHover = false) {
  let playback: PlaybackState = { activeId: script.id, playing: false, progress: 0, revision: 0, ...first };
  let alive = true;
  let pointer: TeleprompterSnapshot["pointer"];
  let at = Date.now();
  const calls: string[] = [];
  const listeners = new Set<(next: TeleprompterSnapshot) => void>();
  const snapshot = (): TeleprompterSnapshot => ({ scripts: [script], settings: { ...DEFAULT_SETTINGS, speed: 20, countdownSec: 3, pauseOnHover }, playback, instance, pointer, at: (at += 1) });
  const ctx = {
    host: {
      on: (_topic: string, listener: (next: TeleprompterSnapshot) => void) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
      call: async (method: string, params?: Partial<PlaybackState>) => {
        if (!alive) throw new Error("the plugin host is not connected");
        calls.push(method);
        if (method === METHODS.setProgress) playback = { ...playback, ...params };
        if (method === METHODS.resume) playback = { ...playback, ...params, revision: 1, resumed: true };
        const next = snapshot();
        if (method !== METHODS.snapshot) for (const listener of listeners) listener(next);
        return next;
      },
    },
    slots: { add: (_slot: string, view: { component: ComponentType }) => void (component = view.component) },
  };
  let component: ComponentType | null = null;
  apply(ctx as unknown as Context);
  const View = component as unknown as ComponentType;
  const root = createRoot(document.getElementById("root")!);
  root.render(<View />);
  const point = (next: TeleprompterSnapshot["pointer"]) => {
    pointer = next;
    for (const listener of listeners) listener(snapshot());
  };
  return { calls, point, die: () => (alive = false), remove: () => root.unmount() };
}

try {
  const first = startPlugin("first", { playing: true, progress: 0.5, revision: 3, resumed: true });
  await until(() => share() > 0.5, "讲稿从一半的地方往下滚");
  await wait(1000);
  first.die();
  const reached = share();
  await wait(1000);
  check(share() > reached, "插件断开期间接着滚");
  const left = share();
  first.remove();

  const second = startPlugin("second", {});
  await until(() => second.calls.includes(METHODS.resume), "窗口把播放进度交给重启后的插件");
  await until(() => share() > left - 0.03, "讲稿回到断开前的位置");
  const back = share();
  check(document.querySelector(".fuyu-prompter__countdown") === null, "不重新倒数");
  await until(() => share() > back, "讲稿接着往下滚");
  check(second.calls.filter((method) => method === METHODS.resume).length === 1, "只交一次");
  second.remove();

  const badge = () => document.querySelector(".fuyu-prompter__badge") !== null;
  const stage = () => document.querySelector<HTMLElement>(".fuyu-prompter__stage")!;
  const stands = async (text: string) => {
    await until(badge, `${text}：显示悬停暂停`);
    const at = share();
    await wait(400);
    check(share() === at, `${text}：讲稿停住`);
  };
  const rolls = async (text: string) => {
    const at = share();
    await until(() => !badge() && share() > at, text);
  };
  const third = startPlugin("third", { playing: true, revision: 1, resumed: true }, true);
  await until(() => share() > 0, "鼠标不在窗口里时照常滚");
  third.point("hovering");
  await stands("窗口没有焦点，鼠标移进来");
  third.point("outside");
  await rolls("鼠标移走后接着滚");
  third.point("inside");
  await rolls("鼠标在窗口里但不算悬停时照常滚");
  stage().dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
  await stands("窗口有焦点，鼠标移到讲稿上");
  third.point("outside");
  await rolls("网页没收到离开、但鼠标已经不在窗口里时接着滚");
  third.remove();
  results.textContent = messages.join("\n");
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
