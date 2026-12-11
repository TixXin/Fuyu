import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/features/plugin-kernel/PluginSlot.css";
import "../../../packages/plugin-base/src/client/ui.css";
import { Button, EmptyState, ListRow, SegmentedControl, Select, Spinner, Switch, TextInput } from "../../../packages/plugin-base/src/client/ui.mjs";
import { runOverlays } from "./pluginUiOverlays";
import { pressKeys } from "./realKeys";
import { backdrop, contrast, rgba, textContrast } from "./uiContrast";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

const LONG = "一个很长很长的插件按钮名字，长到一行放不下也不能撑破卡片".repeat(2);
const submitted: string[] = [];
const typed: string[] = [];
const composed: string[] = [];
const picked: string[] = [];
const activated: string[] = [];
const SOURCES = [
  { value: "auto", label: "自动（按所在地区选数据源）" },
  { value: "open-meteo", label: "Open-Meteo" },
  { value: "long", label: LONG },
  { value: "off", label: "停用的数据源", disabled: true },
];
const UNITS = [
  { value: "c", label: "摄氏" },
  { value: "f", label: "华氏" },
  { value: "k", label: "开尔文", disabled: true },
  { value: "long", label: LONG },
];

const SPEEDS = [
  { value: "kmh", label: "km/h" },
  { value: "ms", label: "m/s" },
  { value: "system", label: "跟随系统" },
  { value: "level", label: "级" },
];

function Kit({ tone }: { tone: "dark" | "light" }) {
  const [on, setOn] = useState(false);
  const [text, setText] = useState("");
  const [query, setQuery] = useState("");
  const [starred, setStarred] = useState(false);
  const [source, setSource] = useState("auto");
  const [every, setEvery] = useState("30");
  const [unit, setUnit] = useState("c");
  const [speed, setSpeed] = useState("kmh");
  return (
    <div className={tone === "light" ? "tone island-light" : "tone"} data-tone={tone}>
      <div className="plugin-slot">
        <div style={{ display: "flex", gap: 6, minWidth: 0 }}>
          <Button variant="primary" onClick={() => activated.push(`${tone}:save`)}>保存</Button>
          <Button>取消</Button>
          <Button variant="ghost" size="sm">更多</Button>
          <Button variant="danger" disabled>删除</Button>
          <Button variant="ghost" size="sm" icon="★" ariaLabel="收藏" pressed={starred} onClick={() => setStarred(!starred)} />
        </div>
        <div style={{ display: "flex", gap: 6 }}>
          <Button variant="danger" size="sm" className="remove-button">移除城市</Button>
        </div>
        <Button className="long-button">{LONG}</Button>
        <ListRow title="东京" subtitle="晴 18°，明天有雨" trailing="12:30" onClick={() => activated.push(`${tone}:row`)} selected />
        <ListRow title={LONG} subtitle={LONG} />
        <Switch checked={on} onChange={setOn} label="每天早上提醒" />
        <Switch checked={false} label={LONG} className="long-switch" />
        <TextInput label="城市" value={text} onChange={setText} onSubmit={(value) => submitted.push(`${tone}:${value}`)} placeholder="输入城市名" />
        <TextInput ariaLabel="搜索城市" className="search-field" value={query} onChange={(value, state) => (setQuery(value), typed.push(`${tone}:${value}:${state.composing}`))} onCompositionEnd={(value) => composed.push(`${tone}:${value}`)} placeholder="搜索" />
        <Select label="天气数据源" className="source-field" value={source} options={SOURCES} onChange={(value) => (setSource(value), picked.push(`${tone}:source:${value}`))} />
        <Select ariaLabel="刷新间隔" size="sm" className="every-field" value={every} options={[{ value: "15", label: "15 分钟" }, { value: "30", label: "30 分钟" }]} onChange={(value) => (setEvery(value), picked.push(`${tone}:every:${value}`))} />
        <SegmentedControl ariaLabel="温度单位" value={unit} options={UNITS} onChange={(value) => (setUnit(value), picked.push(`${tone}:unit:${value}`))} />
        <div className="speed-row" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
          <span style={{ color: "var(--fuyu-plugin-text)" }}>风速单位</span>
          <span style={{ display: "inline-flex" }}>
            <SegmentedControl ariaLabel="风速单位" size="sm" value={speed} options={SPEEDS} onChange={setSpeed} />
          </span>
        </div>
        <EmptyState title="还没有城市" description="加一个城市，岛上就会显示那里的天气。" action={<Button size="sm">添加城市</Button>} />
        <Spinner label="正在加载" />
      </div>
    </div>
  );
}

const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (ok: unknown, message: string) => {
  if (!ok) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const $ = <T extends Element = HTMLElement>(selector: string, root: ParentNode = document) => root.querySelector<T>(selector);
const $$ = <T extends Element = HTMLElement>(selector: string, root: ParentNode = document) => [...root.querySelectorAll<T>(selector)];
const tone = (name: string) => $(`[data-tone=${name}]`)!;
const color = (element: Element | null, property = "color") => (element ? getComputedStyle(element).getPropertyValue(property) : "");
const READABLE: [string, string, number][] = [
  ["主按钮（强调色底）", ".fuyu-ui-button--primary", 3],
  ["普通按钮", ".fuyu-ui-button--secondary", 4.5],
  ["轻按钮", ".fuyu-ui-button--ghost", 4.5],
  ["危险按钮", ".remove-button", 4.5],
  ["行标题", ".fuyu-ui-row__title", 4.5],
  ["行副标题", ".fuyu-ui-row__subtitle", 3],
  ["行尾文字", ".fuyu-ui-row__trailing", 3],
  ["开关文字", ".fuyu-ui-switch__label", 4.5],
  ["输入框标题", ".fuyu-ui-field__label", 3],
  ["输入框", ".fuyu-ui-input", 4.5],
  ["下拉框", ".fuyu-ui-select__control", 4.5],
  ["选中的分段（强调色底）", ".fuyu-ui-segmented__item--on", 3],
  ["没选中的分段", ".fuyu-ui-segmented__item:not(.fuyu-ui-segmented__item--on):not(:disabled)", 4.5],
  ["空状态标题", ".fuyu-ui-empty__title", 4.5],
  ["空状态说明", ".fuyu-ui-empty__description", 3],
  ["加载中文字", ".fuyu-ui-spinner__label", 3],
];
const TAB_STOPS = ["保存", "取消", "更多", "收藏", "移除城市", "一个很长", "东京", "每天早上提醒", "一个很长", "城市", "搜索城市", "天气数据源", "刷新间隔", "摄氏", "km/h", "添加城市"];
const stopName = (element: Element | null) => {
  if (!element) return "无";
  const labelled = element.id ? document.querySelector(`label[for="${element.id}"]`)?.textContent : null;
  return element.getAttribute("aria-label") ?? labelled ?? (element.textContent ?? "").trim();
};
const ratios = (pairs: [string, number, number][]) => pairs.map(([label, ratio]) => `${label} ${ratio.toFixed(1)}`).join("、");
const overflowing = (root: Element) => $$<HTMLElement>("*", root).filter((element) => element.getBoundingClientRect().right > root.getBoundingClientRect().right + 0.5);

async function run() {
  await act(async () => createRoot(stage).render(<><Kit tone="dark" /><Kit tone="light" /></>));
  for (const name of ["dark", "light"]) {
    const root = tone(name);
    check($$(".fuyu-ui-button", root).length === 8 && $(".fuyu-ui-row", root) && $("[role=switch]", root) && $(".fuyu-ui-input", root) && $(".fuyu-ui-empty", root) && $("[role=status].fuyu-ui-spinner", root) && $("select.fuyu-ui-select__control", root) && $("[role=radiogroup].fuyu-ui-segmented", root), `${name}：八种组件都画出来了`);
    check(overflowing(root).length === 0, `${name}：长按钮名和长行字都收在卡片里`);
    const primary = $(".fuyu-ui-button--primary", root);
    check(color(primary) !== color(primary, "background-color"), `${name}：主按钮的字和底色分得开`);
    check($<HTMLButtonElement>(".fuyu-ui-button--danger", root)!.disabled && $(".fuyu-ui-row--action", root)?.tagName === "BUTTON" && $(".fuyu-ui-row:not(.fuyu-ui-row--action)", root)?.tagName === "DIV", `${name}：停用的按钮按不了，能点的行是按钮、只看的行不是`);
    check(getComputedStyle($(".fuyu-ui-spinner__ring", root)!).animationName === "fuyu-ui-spin", `${name}：加载中在转`);
    check(getComputedStyle($(".fuyu-ui-select__control", root)!).colorScheme === name, `${name}：下拉框按${name === "dark" ? "深" : "浅"}色画系统的弹出列表`);
    const measured = READABLE.map(([label, selector, min]): [string, number, number] => [label, textContrast($(selector, root)!), min]);
    const faint = measured.filter(([, ratio, min]) => ratio < min);
    check(faint.length === 0, `${name}：每个组件的字和底色对比够（正文 4.5，次要文字和强调色底上的字 3）：${faint.length ? `不够的 ${ratios(faint)}` : ratios(measured)}`);
    const knob = (selector: string) => contrast(getComputedStyle($(`${selector} .fuyu-ui-switch__knob`, root)!).backgroundColor, backdrop($(`${selector} .fuyu-ui-switch__track`, root)!));
    const onGroup = $(".fuyu-ui-segmented__item--on", root)!;
    const marks: [string, number, number][] = [
      ["关着的开关圆钮", knob(".long-switch"), 3],
      ["加载圈", contrast(getComputedStyle($(".fuyu-ui-spinner__ring", root)!).borderTopColor, backdrop($(".fuyu-ui-spinner", root)!)), 3],
      ["选中分段的底", contrast(rgba(getComputedStyle(onGroup).backgroundColor), backdrop(onGroup.parentElement!)), 3],
    ];
    const weak = marks.filter(([, ratio, min]) => ratio < min);
    check(weak.length === 0, `${name}：开关圆钮、加载圈、选中分段这些不是字的标记和底色对比够 3：${weak.length ? `不够的 ${ratios(weak)}` : ratios(marks)}`);
    const on = $(".fuyu-ui-segmented__item--on", root);
    check(color(on) !== color(on, "background-color") && color(on, "background-color") !== color($(".fuyu-ui-segmented__item:not(.fuyu-ui-segmented__item--on)", root), "background-color"), `${name}：分段选择里选中的那段看得出来，字和底色分得开`);
    const fitted = $$<HTMLElement>(".speed-row .fuyu-ui-segmented__item", root);
    const cut = fitted.filter((item) => { const text = item.querySelector<HTMLElement>(".fuyu-ui-segmented__text")!; return text.scrollWidth > text.clientWidth; }).map((item) => item.textContent);
    const row = $(".speed-row", root)!.getBoundingClientRect();
    const group = $(".speed-row .fuyu-ui-segmented", root)!.getBoundingClientRect();
    check(fitted.length === 4 && cut.length === 0 && group.right <= row.right + 0.5, `${name}：放在按内容收缩的设置行右边时，短文字不截断、不伸出这一行（截断的：${cut.join("、") || "无"}）`);
    const squeezed = $$<HTMLElement>(".fuyu-ui-segmented:not(.fuyu-ui-segmented--sm) .fuyu-ui-segmented__text", root);
    const longText = squeezed.find((text) => text.textContent === LONG)!;
    check(longText.scrollWidth > longText.clientWidth && squeezed.filter((text) => text !== longText).every((text) => text.scrollWidth <= text.clientWidth) && $(".fuyu-ui-segmented:not(.fuyu-ui-segmented--sm)", root)!.getBoundingClientRect().right <= root.getBoundingClientRect().right, `${name}：挤不下时只有长的那段收成省略号，整组不撑破卡片`);
  }
  check(color($(".fuyu-ui-row__title", tone("dark"))) !== color($(".fuyu-ui-row__title", tone("light"))), "深浅两套主题下文字颜色跟着变");
  check(color($(".fuyu-ui-input", tone("dark")), "background-color") !== color($(".fuyu-ui-input", tone("light")), "background-color"), "输入框底色跟着深浅变");
  check(color($(".fuyu-ui-select__control", tone("dark"))) !== color($(".fuyu-ui-select__control", tone("light"))), "下拉框的字跟着深浅变");

  const root = tone("dark");
  $<HTMLButtonElement>(".fuyu-ui-button--primary", root)!.focus();
  const stops = [document.activeElement];
  const rings: [string, number, number][] = [];
  for (let at = 1; at < TAB_STOPS.length * 2; at += 1) {
    await act(async () => pressKeys("Tab"));
    const stop = document.activeElement!;
    const style = getComputedStyle(stop);
    stops.push(stop);
    rings.push([stopName(stop).slice(0, 6), style.outlineStyle === "none" ? 0 : contrast(style.outlineColor, backdrop(stop.parentElement!)), 3]);
  }
  const names = stops.map(stopName);
  const expected = [...TAB_STOPS, ...TAB_STOPS];
  const inTone = stops.map((stop, at) => tone(at < TAB_STOPS.length ? "dark" : "light").contains(stop));
  check(names.every((stopped, at) => stopped.startsWith(expected[at])) && inTone.every(Boolean), `真按 Tab 依次走到每个能用的组件：停用的按钮、没选中的分段和只看的行跳过（${names.map((stopped) => stopped.slice(0, 6)).join(" → ")}）`);
  const hidden = rings.filter(([, ratio, min]) => ratio < min);
  check(hidden.length === 0, `Tab 走到的组件深浅两套都有看得清的焦点框（和底色对比够 3）${hidden.length ? `，看不清的：${ratios(hidden)}` : ""}`);
  await act(async () => pressKeys("Shift+Tab"));
  check(stopName(document.activeElement).startsWith("km/h") && tone("light").contains(document.activeElement), `Shift+Tab 往回走一步（停在 ${stopName(document.activeElement)}）`);

  $<HTMLButtonElement>(".fuyu-ui-button--primary", root)!.focus();
  await act(async () => pressKeys("Enter", " "));
  $<HTMLButtonElement>(".fuyu-ui-row--action", root)!.focus();
  await act(async () => pressKeys("Enter", " "));
  check(activated.join() === "dark:save,dark:save,dark:row,dark:row", `按钮和能点的行，回车、空格都触发（${activated.join()}）`);
  const toggle = $<HTMLButtonElement>("[role=switch]", root)!;
  toggle.focus();
  await act(async () => pressKeys(" "));
  check(toggle.getAttribute("aria-checked") === "true" && toggle.classList.contains("fuyu-ui-switch--on"), "开关按空格就打开，aria-checked 跟着变");
  await act(async () => pressKeys("Enter"));
  check(toggle.getAttribute("aria-checked") === "false", "开关按回车关上");
  const input = $<HTMLInputElement>(".fuyu-ui-input", root)!;
  const label = $<HTMLLabelElement>(".fuyu-ui-field__label", root)!;
  check(label.htmlFor === input.id && input.id !== "", "输入框的标题和输入框连着，读屏读得出");
  input.focus();
  await act(async () => pressKeys("o", "s", "a", "k", "a", "Enter"));
  check(input.value === "osaka" && submitted.join() === "dark:osaka", "用键盘打字再按回车，交出当前的字");
  const star = $<HTMLButtonElement>("[aria-label=收藏]", root)!;
  check(star.getAttribute("aria-pressed") === "false" && !$(".fuyu-ui-button--primary", root)!.hasAttribute("aria-pressed"), "只有图标的切换按钮有读屏标签和按下状态，普通按钮没有按下状态");
  star.focus();
  await act(async () => pressKeys(" "));
  check(star.getAttribute("aria-pressed") === "true", "切换按钮按空格，aria-pressed 跟着变");
  const longLabel = $(".long-switch .fuyu-ui-switch__label", root)!;
  const lineHeight = parseFloat(getComputedStyle(longLabel).lineHeight) || 16;
  check(longLabel.getBoundingClientRect().height > lineHeight * 1.5 && longLabel.scrollWidth <= longLabel.clientWidth + 1, "开关的长文字折行显示，不截断");
  const search = $<HTMLInputElement>(".search-field .fuyu-ui-input", root)!;
  check(search.getAttribute("aria-label") === "搜索城市" && !$(".search-field .fuyu-ui-field__label", root), "没有可见标题的输入框有读屏标签");
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  const typeInto = async (value: string, composing: boolean) => {
    await act(async () => {
      setValue.call(search, value);
      search.dispatchEvent(new InputEvent("input", { bubbles: true, isComposing: composing }));
    });
  };
  await act(async () => search.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true })));
  await typeInto("dong", true);
  await act(async () => {
    setValue.call(search, "东京");
    search.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "东京" }));
  });
  await typeInto("东京", false);
  check(typed.join() === "dark:dong:true,dark:东京:false" && composed.join() === "dark:东京", "输入法拼字时 onChange 标着 composing，拼完交出最后的字");
  const source = $<HTMLSelectElement>(".source-field select", root)!;
  check($<HTMLLabelElement>(".source-field .fuyu-ui-field__label", root)!.htmlFor === source.id && source.id !== "", "下拉框的标题和下拉框连着");
  check($(".every-field select", root)!.getAttribute("aria-label") === "刷新间隔" && !$(".every-field .fuyu-ui-field__label", root), "没有可见标题的下拉框有读屏标签");
  check(source.options[3].disabled && source.options[2].textContent === LONG, "停用的选项选不了，长选项照原文给系统列表");
  source.focus();
  await act(async () => pressKeys("o"));
  const every = $<HTMLSelectElement>(".every-field select", root)!;
  every.focus();
  await act(async () => pressKeys("1"));
  check(source.value === "open-meteo" && every.value === "15" && picked.join() === "dark:source:open-meteo,dark:every:15", `下拉框聚焦后用键盘打首字选中那一项，交出它的值（${picked.join()}）`);
  const group = $("[role=radiogroup]", root)!;
  const radios = $$<HTMLButtonElement>("[role=radio]", group);
  check(group.getAttribute("aria-label") === "温度单位" && radios.length === 4 && radios[0].getAttribute("aria-checked") === "true", "分段选择是有读屏标签的一组单选，选中的那段标着 aria-checked");
  check(radios.map((radio) => radio.tabIndex).join() === "0,-1,-1,-1" && radios[2].disabled, "分段选择只有选中的那段在 Tab 顺序里，停用的那段按不了");
  const press = async (key: string) => {
    await act(async () => pressKeys(key));
    return `${radios.findIndex((radio) => radio === document.activeElement)}:${radios.findIndex((radio) => radio.getAttribute("aria-checked") === "true")}`;
  };
  radios[0].focus();
  const moves = [await press("ArrowRight"), await press("ArrowRight"), await press("ArrowRight"), await press("End"), await press("Home"), await press("ArrowLeft")];
  check(moves.join() === "1:1,3:3,0:0,3:3,0:0,3:3", `方向键、Home、End 换选中的那段，焦点跟着走，跳过停用的、首尾相接（${moves.join()}）`);
  check(radios.map((radio) => radio.tabIndex).join() === "-1,-1,-1,0", "换了以后 Tab 顺序里的是新选中的那段");
  await act(async () => radios[1].click());
  check(radios[1].getAttribute("aria-checked") === "true" && picked[picked.length - 1] === "dark:unit:f", "点一段就选中它");

  await runOverlays(document.getElementById("overlays")!, check);

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
}

run().catch((error: unknown) => {
  results.textContent = `${messages.join("\n")}\n\n✗ ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
});
