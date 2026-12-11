import { act, useState } from "react";
import { createPortal } from "react-dom";
import { createRoot } from "react-dom/client";
import { Button, Checkbox, Dialog, Menu, Popover, Slider, Tabs, Textarea, installPortal, useToast } from "../../../packages/plugin-base/src/client/ui.mjs";
import { pressKeys } from "./realKeys";
import { backdrop, contrast, rgba, textContrast } from "./uiContrast";

type Check = (ok: unknown, message: string) => void;

const events: string[] = [];
const FILTERS = ["晴天", "多云", "下雨", "下雪", "大风", "雾霾"];
const SORTS = [
  { type: "label" as const, label: "排序" },
  { id: "name", label: "按名字", kind: "radio" as const, checked: true },
  { id: "temp", label: "按温度", kind: "radio" as const, checked: false },
  { type: "separator" as const },
  { id: "pin", label: "置顶", disabled: true },
  { id: "rename", label: "重命名", hint: "F2" },
  { id: "remove", label: "移除城市", danger: true },
];
const TABS = [
  { value: "now", label: "现在", panel: <span>18° 晴</span> },
  { value: "hours", label: "逐时", panel: <span>每小时的预报</span> },
  { value: "radar", label: "雷达", disabled: true, panel: <span>雷达图</span> },
  { value: "days", label: "七天", panel: <span>一周的预报</span> },
];

function Overlays({ tone }: { tone: "dark" | "light" }) {
  const [picked, setPicked] = useState<string[]>(["晴天"]);
  const [asking, setAsking] = useState(false);
  const [tab, setTab] = useState("now");
  const [note, setNote] = useState("");
  const [volume, setVolume] = useState(40);
  const [agree, setAgree] = useState(false);
  const toast = useToast();
  const flip = (name: string) => setPicked((list) => (list.includes(name) ? list.filter((item) => item !== name) : [...list, name]));
  return (
    <div className={tone === "light" ? "tone island-light" : "tone"} data-overlay-tone={tone}>
      <div className="plugin-slot" data-slot="island.page/v1">
        <div className="clip">
          <span className="clip__title">天气</span>
          <div className="clip__bar">
            <Popover trigger={<Button size="sm">筛选</Button>} ariaLabel="筛选天气" className="filter-popover">
              <div className="filter-list">
                {FILTERS.map((name) => <Checkbox key={name} label={name} checked={picked.includes(name)} onChange={() => flip(name)} />)}
              </div>
            </Popover>
            <Menu trigger={<Button size="sm">更多</Button>} ariaLabel="更多操作" items={SORTS} onSelect={(id) => events.push(`${tone}:menu:${id}`)} placement="bottom-end" />
            <Button size="sm" variant="danger" onClick={() => setAsking(true)}>删除</Button>
            <Button size="sm" onClick={() => toast.show("已保存", { tone: "success", duration: 300, onClose: () => events.push(`${tone}:toast-gone`) })}>保存</Button>
          </div>
        </div>
        <Dialog
          open={asking}
          onClose={() => (setAsking(false), events.push(`${tone}:dialog-dismiss`))}
          title="删除东京？"
          description="删掉以后岛上不再显示这座城市的天气。"
          actions={<><Button onClick={() => setAsking(false)}>取消</Button><Button variant="danger" onClick={() => (setAsking(false), events.push(`${tone}:dialog-confirm`))}>删除</Button></>}
        />
        {toast.toasts}
        <Tabs ariaLabel="预报" value={tab} tabs={TABS} onChange={setTab} />
        <Textarea label="备注" value={note} maxLength={40} onChange={setNote} onSubmit={(value) => events.push(`${tone}:note:${value}`)} />
        <Slider label="音量" value={volume} step={5} showValue valueText={(value) => `${value}%`} onChange={setVolume} />
        <Checkbox label="同意上传位置" description="只用来查当地天气。" checked={agree} onChange={setAgree} />
        <Checkbox label="全选城市" checked={false} indeterminate className="some-cities" />
      </div>
    </div>
  );
}

const $ = <T extends Element = HTMLElement>(selector: string, root: ParentNode = document) => root.querySelector<T>(selector);
const $$ = <T extends Element = HTMLElement>(selector: string, root: ParentNode = document) => [...root.querySelectorAll<T>(selector)];
const last = () => events[events.length - 1];
const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const control = (root: Element, text: string) => $$<HTMLButtonElement>("button", root).find((button) => button.textContent === text)!;

async function until(ready: () => unknown, what: string, timeout = 3000) {
  const end = performance.now() + timeout;
  while (!ready()) {
    if (performance.now() > end) throw new Error(`等不到：${what}`);
    await act(async () => sleep(50));
  }
}

function outside(layer: Element, clip: Element) {
  const box = layer.getBoundingClientRect();
  const frame = clip.getBoundingClientRect();
  const x = box.left + Math.min(box.width / 2, 40);
  if (box.bottom > frame.bottom + 8) return { x, y: (Math.max(frame.bottom, box.top) + box.bottom) / 2 };
  if (box.top < frame.top - 8) return { x, y: (box.top + Math.min(frame.top, box.bottom)) / 2 };
  return null;
}

export async function runOverlays(host: HTMLElement, check: Check) {
  installPortal(createPortal);
  await act(async () => createRoot(host).render(<><Overlays tone="dark" /><Overlays tone="light" /></>));
  const inks: Record<string, string> = {};
  for (const name of ["dark", "light"]) {
    const root = $(`[data-overlay-tone=${name}]`)!;
    const clip = $(".clip", root)!;
    clip.scrollIntoView({ block: "center" });
    const opener = control(root, "筛选");
    check(opener.getAttribute("aria-haspopup") === "dialog" && opener.getAttribute("aria-expanded") === "false", `${name}：弹层的触发按钮标着 aria-haspopup，收着时 aria-expanded 是 false`);
    await act(async () => opener.click());
    await until(() => $(".filter-popover")?.style.visibility === "", `${name} 的弹层摆好位置`);
    const popover = $(".filter-popover")!;
    const point = outside(popover, clip);
    const hit = point ? document.elementFromPoint(point.x, point.y) : null;
    check(!clip.contains(popover) && point && popover.contains(hit), `${name}：插槽里打开的弹层画在插槽外面，伸出插槽圆角框的那部分看得见、点得到（不被裁切）`);
    check(opener.getAttribute("aria-expanded") === "true" && opener.getAttribute("aria-controls") === popover.id && popover.getAttribute("role") === "dialog", `${name}：打开后 aria-expanded 是 true，aria-controls 指向弹层`);
    check(popover.contains(document.activeElement), `${name}：弹层打开后焦点进到里面`);
    const fill = rgba(getComputedStyle(popover).backgroundColor);
    const ratio = textContrast($(".fuyu-ui-checkbox__label", popover)!);
    inks[name] = getComputedStyle($(".fuyu-ui-checkbox__label", popover)!).color;
    check(fill[3] === 1 && ratio >= 4.5, `${name}：弹层底色不透明，里面的字和底色对比 ${ratio.toFixed(1)}（够 4.5）`);
    await act(async () => $<HTMLInputElement>(".fuyu-ui-checkbox__input", popover)!.focus());
    await act(async () => pressKeys(" "));
    check(!$<HTMLInputElement>(".fuyu-ui-checkbox__input", popover)!.checked && $(".filter-popover") === popover, `${name}：在弹层里按空格勾掉一项，弹层不关`);
    await act(async () => pressKeys("Escape"));
    check(!$(".filter-popover") && document.activeElement === opener && opener.getAttribute("aria-expanded") === "false", `${name}：按 Esc 关掉弹层，焦点回到触发按钮`);
    await act(async () => opener.click());
    await act(async () => document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true })));
    check(!$(".filter-popover"), `${name}：点弹层外面就关上`);

    const more = control(root, "更多");
    more.focus();
    await act(async () => pressKeys("ArrowDown"));
    await until(() => $("[role=menu]"), `${name} 的菜单打开`);
    const menu = $("[role=menu]")!;
    const items = $$<HTMLButtonElement>("[role^=menuitem]", menu);
    check(menu.getAttribute("aria-label") === "更多操作" && items.length === 5 && items[0].getAttribute("role") === "menuitemradio" && items[0].getAttribute("aria-checked") === "true" && $("[role=separator]", menu), `${name}：菜单有读屏标签，单选项标着 menuitemradio 和 aria-checked，有分隔线`);
    check(document.activeElement === items[0] && !clip.contains(menu), `${name}：按下箭头打开菜单，焦点在选中的那项上；菜单画在插槽外面`);
    const name2 = () => document.activeElement?.textContent ?? "";
    const walk: string[] = [];
    for (const key of ["ArrowDown", "ArrowDown", "End", "Home", "ArrowUp", "y"]) {
      await act(async () => pressKeys(key));
      walk.push(name2().slice(0, 3));
    }
    check(walk.join() === "按温度,重命名,移除城,按名字,移除城,移除城", `${name}：方向键、Home、End 在菜单里走，跳过停用的「置顶」、首尾相接（${walk.join()}）`);
    await act(async () => pressKeys("ArrowUp", "Enter"));
    check(!$("[role=menu]") && last() === `${name}:menu:rename` && document.activeElement === more, `${name}：回车选中「重命名」，菜单关上、焦点回到触发按钮（${last()}）`);
    await act(async () => more.click());
    await until(() => $("[role=menu]"), `${name} 的菜单再次打开`);
    await act(async () => pressKeys("Escape"));
    check(!$("[role=menu]") && document.activeElement === more, `${name}：菜单按 Esc 关上`);

    const remove = control(root, "删除");
    remove.focus();
    await act(async () => remove.click());
    await until(() => $("[role=dialog][aria-modal=true]"), `${name} 的对话框打开`);
    const dialog = $("[role=dialog][aria-modal=true]")!;
    check(document.getElementById(dialog.getAttribute("aria-labelledby")!)?.textContent === "删除东京？" && document.getElementById(dialog.getAttribute("aria-describedby")!)?.textContent?.startsWith("删掉以后"), `${name}：对话框用标题和说明做读屏名字`);
    const buttons = $$<HTMLButtonElement>("button", dialog);
    check(document.activeElement === buttons[0], `${name}：对话框打开后焦点在第一个按钮`);
    await act(async () => pressKeys("Tab", "Tab"));
    const wrapped = document.activeElement === buttons[0];
    await act(async () => pressKeys("Shift+Tab"));
    check(wrapped && document.activeElement === buttons[1], `${name}：Tab 和 Shift+Tab 在对话框里转圈，出不去`);
    await act(async () => pressKeys("Escape"));
    check(!$("[role=dialog][aria-modal=true]") && document.activeElement === remove && last() === `${name}:dialog-dismiss`, `${name}：对话框按 Esc 关上，焦点回到打开它的按钮`);

    await act(async () => control(root, "保存").click());
    await until(() => $(".fuyu-ui-toast"), `${name} 的提示出现`);
    const toast = $(".fuyu-ui-toast")!;
    const region = toast.closest(".fuyu-ui-toast-region");
    check(region && region.parentElement === document.body && toast.getAttribute("role") === "status" && $(".fuyu-ui-toast__close", toast)?.getAttribute("aria-label") === "关闭", `${name}：提示画在窗口底部的提示区，读屏按 status 读，关闭按钮有中文标签`);
    await until(() => !$(".fuyu-ui-toast"), `${name} 的提示自己消失`);
    check(last() === `${name}:toast-gone` && !$(".fuyu-ui-toast-region"), `${name}：提示到时间自己消失，提示区跟着拿掉`);
  }
  check(inks.dark !== inks.light, `弹层里的字跟着插槽的深浅变（${inks.dark} / ${inks.light}）`);

  const root = $("[data-overlay-tone=dark]")!;
  const tabs = $$<HTMLButtonElement>("[role=tab]", root);
  check($("[role=tablist]", root)?.getAttribute("aria-label") === "预报" && tabs.map((tab) => tab.tabIndex).join() === "0,-1,-1,-1" && tabs[2].disabled, "标签页是有读屏标签的 tablist，只有选中的在 Tab 顺序里，停用的按不了");
  tabs[0].focus();
  const steps: string[] = [];
  for (const key of ["ArrowRight", "ArrowRight", "ArrowLeft", "End", "Home"]) {
    await act(async () => pressKeys(key));
    const on = tabs.findIndex((tab) => tab.getAttribute("aria-selected") === "true");
    steps.push(`${tabs.indexOf(document.activeElement as HTMLButtonElement)}:${on}`);
  }
  check(steps.join() === "1:1,3:3,1:1,3:3,0:0", `方向键、Home、End 换标签，跳过停用的（${steps.join()}）`);
  const panel = $("[role=tabpanel]", root)!;
  check(panel.getAttribute("aria-labelledby") === tabs[0].id && panel.textContent === "18° 晴", "标签面板跟着选中的标签，读屏名字是标签");

  const area = $<HTMLTextAreaElement>(".fuyu-ui-textarea", root)!;
  check($<HTMLLabelElement>("label[for]", area.parentElement!)?.htmlFor === area.id, "多行输入框的标题和输入框连着");
  area.focus();
  await act(async () => pressKeys("o", "k", "Enter", "Control+Enter"));
  check(area.value === "ok\n" && last() === "dark:note:ok\n" && $(".fuyu-ui-textarea__count", root)?.textContent === "3/40", `回车换行，Ctrl+Enter 交出内容，字数跟着变（${JSON.stringify(last())}）`);

  const slider = $<HTMLInputElement>(".fuyu-ui-slider__control", root)!;
  slider.focus();
  await act(async () => pressKeys("ArrowRight", "ArrowRight"));
  check(slider.value === "50" && slider.getAttribute("aria-valuetext") === "50%" && $(".fuyu-ui-slider__value", root)?.textContent === "50%", `滑块按方向键一步 5，读屏读 50%（${slider.value}）`);

  const agree = $<HTMLInputElement>(".fuyu-ui-checkbox__input[aria-describedby]", root)!;
  agree.focus();
  await act(async () => pressKeys(" "));
  check(agree.checked && $(".fuyu-ui-checkbox--on", root)?.contains(agree) && document.getElementById(agree.getAttribute("aria-describedby")!)?.textContent === "只用来查当地天气。", "复选框按空格勾上，说明文字做读屏描述");
  const mark = $(".fuyu-ui-checkbox--on .fuyu-ui-checkbox__box", root)!;
  await until(() => mark.getAnimations().length === 0, "复选框的变色过渡结束");
  check(contrast(getComputedStyle(mark).backgroundColor, backdrop(mark.parentElement!)) >= 3, "勾上的复选框和底色对比够 3");
  check($<HTMLInputElement>(".some-cities input", root)!.indeterminate, "半选的复选框是 indeterminate，读屏读作部分选中");
}
