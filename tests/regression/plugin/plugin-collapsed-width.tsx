import { act, StrictMode, useMemo, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { boxWidth, flexBoxes, isOpenButton } from "../../../src/desktop/ui/windows/island/useCollapsedOverflow";
import { useCollapsedGauges } from "../../../src/desktop/ui/windows/island/useCollapsedGauges";
import { useCollapsedWidth } from "../../../src/desktop/ui/windows/island/useCollapsedWidth";
import { PILL_TEXT_FLOOR } from "../../../src/desktop/ui/windows/island/usePillOverflow";
import { MAX_FITTED_COLLAPSED_WIDTH, maxCollapsedIslandWidth } from "../../../src/desktop/ui/windows/island/layout";
import type { IslandFeatures } from "../../../src/desktop/ui/windows/island/features";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { measureBarUsage } from "../../../src/desktop/ui/features/plugin-kernel/barMeasure";
import { useFixtureLines } from "../shared/islandLines";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
mockIPC(() => undefined, { shouldMockEvents: true });
localStorage.removeItem("fuyu-collapsed-items");

const registry = windowSlots("island");
const external = { external: true };
const FEATURES: IslandFeatures = { todo: true, music: false, clipboard: true, shelf: false, qq: false, wechat: false, qqMail: false, agents: true, translation: false, calendar: false, screenshots: false, timer: false };
const noop = () => {};
const chipStyle: CSSProperties = { display: "inline-flex", gap: 4, whiteSpace: "nowrap", fontSize: 12 };

let setCpu: (value: number) => void = noop;
function MonitorChip() {
  const [cpu, set] = useState(86);
  setCpu = set;
  return <span className="test-monitor-chip" style={chipStyle}><span>CPU {cpu}%</span><span>·</span><span>内存 52%</span></span>;
}
const OldChip = () => <span className="test-old-chip" style={chipStyle}>TYO</span>;
const LongChip = () => <span className="test-long-chip" style={chipStyle}>{"一段很长很长的插件收起项文字，".repeat(4)}</span>;

const WeatherChip = () => <span className="test-weather-chip" style={chipStyle}>晴 18°</span>;
const CountdownChip = () => <span className="test-countdown-chip" style={chipStyle}>还有 12 天</span>;
const WideChip = ({ label }: { label: string }) => <span className="test-wide-chip" style={{ ...chipStyle, width: 120 }}>{label}</span>;

let width = 0;
let setTodo: (title: string | null) => void = noop;
let setScale: (scale: number) => void = noop;
let setExtra: (extra: number) => void = noop;
let setEyes: (on: boolean) => void = noop;
function Collapsed() {
  const [todoTitle, set] = useState<string | null>("整理下周的发布说明");
  const [collapsedScale, updateScale] = useState(1);
  const [widthExtra, updateExtra] = useState(0);
  const [eyes, updateEyes] = useState(false);
  setEyes = updateEyes;
  setTodo = set;
  setScale = updateScale;
  setExtra = updateExtra;
  useFixtureLines({ todoTitle });
  const gauges = useCollapsedGauges(false);
  const slots = useMemo(() => eyes ? { ...gauges, center: <span className="test-eyes" style={{ display: "inline-block", width: 44, height: 20 }} />, centerWidth: 44 } : gauges, [eyes, gauges]);
  width = useCollapsedWidth({ barText: true, noticeText: null, showTitle: false, widthExtra, peeking: false, slots, cap: maxCollapsedIslandWidth(collapsedScale, { widthExtra }) });
  const stageStyle = {
    "--collapsed-island-width": `${width}px`,
    ...(collapsedScale !== 1 ? { "--island-scale": collapsedScale, "--island-collapsed-scale": collapsedScale } : {}),
  } as CSSProperties;
  return <div className="stage stage--collapsed" style={stageStyle}>
    <IslandShell
      mode="collapsed" page="todo" isTucked={false} isDetached={true} showTitle={false}
      showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled" features={FEATURES} collapsedSlots={slots}
      onOpenPage={noop} onPageChange={noop} onWindowDragStart={noop} onCollapse={noop}
      onResetPosition={noop} minimizesToTray onMinimize={noop} onOpenSettings={noop} onOpenTranslator={noop} onTuck={noop} onReveal={noop}
      pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      <span />
    </IslandShell>
  </div>;
}

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const results = document.getElementById("results")!;
const root = document.getElementById("collapsed")!;
const bar = () => root.querySelector<HTMLElement>(".island__collapsed")!;

async function frame() {
  await act(async () => { await new Promise(requestAnimationFrame); });
}

async function settle(ready: () => boolean, label: string) {
  for (let tries = 0; tries < 40; tries += 1) {
    await frame();
    if (ready()) return;
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 50)); });
  }
  throw new Error(`timed out: ${label}`);
}

function whole(selector: string) {
  const chip = bar().querySelector<HTMLElement>(selector);
  if (!chip) return false;
  const [box, shell] = [chip.getBoundingClientRect(), bar().getBoundingClientRect()];
  const fit = chip.closest<HTMLElement>(".island__collapsed-fit");
  return box.left >= shell.left - 0.5 && box.right <= shell.right + 0.5 && fit !== null && !fit.hasAttribute("data-clipped");
}

async function runChecks() {
  await frame();
  const plain = width;
  check(plain > 0 && !bar().querySelector(".island__collapsed-fit"), `没有插件收起项时宽度照旧（${plain}px）`);

  const removeOld = await act(async () => registry.add("island.collapsed/v1", { id: "old-bar", width: 120, component: OldChip }, "@test/old", external));
  await settle(() => width > plain, "declared width");
  check(Math.abs(width - (plain + 128)) <= 4 && whole(".test-old-chip"), `老插件声明的 width: 120 当下限，内容更窄也按 120 加宽（${plain} → ${width}px）`);
  await act(async () => removeOld());
  await settle(() => width === plain, "declared width removed");

  const removeMonitor = await act(async () => registry.add("island.collapsed/v1", { id: "monitor-bar", hideable: true, component: MonitorChip }, "@test/system-monitor", external));
  await settle(() => width > plain && whole(".test-monitor-chip"), "dynamic text");
  check(whole(".test-monitor-chip") && !bar().querySelector(".island__active-task")?.matches(":empty"), `没声明 width 的动态文字按实际宽度算，CPU 和内存都完整显示，待办摘要也还在（${width}px）`);
  const seen = new Set([width]);
  for (const cpu of [8, 100, 9, 99, 12, 100, 7, 86]) {
    await act(async () => setCpu(cpu));
    await frame();
    seen.add(width);
  }
  check(seen.size <= 2 && whole(".test-monitor-chip"), `读数每秒变化时岛宽最多涨一次，不来回变（${[...seen].join(" / ")}px）`);
  const fitting = measureBarUsage(0).items.find((item) => item.id === "monitor-bar")?.box ?? null;
  check(fitting !== null && !fitting.clipped && fitting.wanted === fitting.width && fitting.width === bar().querySelector<HTMLElement>(".test-monitor-chip")!.offsetWidth, `bar usage: an item that fits is measured at its content width (${fitting?.width}px)`);

  const removeLong = await act(async () => registry.add("island.collapsed/v1", { id: "long-bar", component: LongChip }, "@test/z-long", external));
  await settle(() => width === MAX_FITTED_COLLAPSED_WIDTH, "cap");
  await settle(() => !bar().querySelector(".test-long-chip") && bar().querySelector(".island__more-chip")?.textContent === "+1", "behind +N");
  const shell = bar().getBoundingClientRect();
  const quiet = bar().querySelector<HTMLElement>(".island__quiet-button")!.getBoundingClientRect();
  const more = bar().querySelector<HTMLElement>(".island__more-chip")!.getBoundingClientRect();
  check(width === MAX_FITTED_COLLAPSED_WIDTH && quiet.right <= shell.right + 0.5 && quiet.width > 0 && more.right <= quiet.left + 0.5, `超过上限时岛宽停在 ${MAX_FITTED_COLLAPSED_WIDTH}px，「+N」和右边的收起按钮都在岛里`);
  check(whole(".test-monitor-chip") && !bar().querySelector(".island__collapsed-fit[data-clipped]"), "放不下的插件收起项整项收进「+N」，留下的完整显示，不再在右端裁掉");
  check(JSON.parse(localStorage.getItem("fuyu-collapsed-overflow") ?? "[]").join() === "long-bar", "收进「+N」的项目记给设置窗口");
  const usage = measureBarUsage(1);
  const [monitorBox, longBox] = ["monitor-bar", "long-bar"].map((id) => usage.items.find((item) => item.id === id)?.box ?? null);
  check(usage.collapsed && usage.barWidth === bar().offsetWidth && usage.items.map((item) => item.owner).join() === "@test/system-monitor,@test/z-long", `bar usage: the island reports the bar width (${usage.barWidth}px) and whose item each one is`);
  check(monitorBox !== null && !monitorBox.clipped && monitorBox.left >= 0 && monitorBox.left + monitorBox.width <= usage.barWidth! && longBox === null, `bar usage: the item that stays is whole and the one behind +N has no box (${monitorBox?.width}/${monitorBox?.wanted}px)`);

  await act(async () => {
    removeLong();
    removeMonitor();
  });
  await settle(() => width === plain, "all removed");
  check(width === plain && !bar().querySelector(".island__collapsed-fit"), "插件收起项都撤掉后宽度回到原来");

  const removeWeather = await act(async () => registry.add("island.collapsed/v1", { id: "weather-bar", component: WeatherChip }, "@test/weather", external));
  const removeCountdown = await act(async () => registry.add("island.collapsed/v1", { id: "countdown-bar", component: CountdownChip }, "@test/countdown", external));
  await settle(() => whole(".test-weather-chip") && whole(".test-countdown-chip"), "two items with a todo");
  const withTodo = width;
  await act(async () => setTodo(null));
  await settle(() => width < 220 && whole(".test-weather-chip") && whole(".test-countdown-chip"), "bare bar");
  const quietBox = bar().querySelector<HTMLElement>(".island__quiet-button")!.getBoundingClientRect();
  const barBox = bar().getBoundingClientRect();
  check(width < 220 && whole(".test-weather-chip") && whole(".test-countdown-chip") && quietBox.right <= barBox.right + 0.5, `没有待办、只有两个收起项时岛贴着内容变窄，两项都完整（${withTodo} → ${width}px）`);
  const chipsRight = bar().querySelector<HTMLElement>(".test-weather-chip")!.getBoundingClientRect().right;
  check(barBox.right - quietBox.right <= 24 && quietBox.left - chipsRight <= 24, `变窄后没有大段空白（右边距 ${Math.round(barBox.right - quietBox.right)}px）`);
  await act(async () => setTodo("整理下周的发布说明"));
  await settle(() => width === withTodo, "todo back");
  check(width === withTodo, `待办回来后宽度和原来一样（${width}px）`);
  await act(async () => {
    removeWeather();
    removeCountdown();
  });
  await settle(() => width === plain, "bare items removed");

  const removeWides = await act(async () => [
    registry.add("island.collapsed/v1", { id: "wide-1", component: () => <WideChip label="甲项" /> }, "@test/wide-1", external),
    registry.add("island.collapsed/v1", { id: "wide-2", component: () => <WideChip label="乙项" /> }, "@test/wide-2", external),
    registry.add("island.collapsed/v1", { id: "wide-3", component: () => <WideChip label="丙项" /> }, "@test/wide-3", external),
  ]);
  await act(async () => {
    setTodo(null);
    setScale(1.4);
  });
  await settle(() => width >= 380 && bar().querySelectorAll(".test-wide-chip").length === 3, "scaled bare bar fits");
  check(!bar().querySelector(".island__more-chip") && bar().querySelectorAll(".test-wide-chip").length === 3, `放大到 1.4 倍且没有文字时，没到 520 上限的项目不被误收进「+N」（${width}px）`);
  await act(async () => setExtra(180));
  await settle(() => width === MAX_FITTED_COLLAPSED_WIDTH, "scaled bare bar widens with extra");
  check(width === MAX_FITTED_COLLAPSED_WIDTH && !bar().querySelector(".island__more-chip"), `放大到 1.4 倍且拉宽 +180 时岛宽能到上限 ${MAX_FITTED_COLLAPSED_WIDTH}px（${width}px）`);

  const removeBareLong = await act(async () => registry.add("island.collapsed/v1", { id: "bare-long", component: LongChip }, "@test/bare-long", external));
  await settle(() => bar().querySelector(".island__more-chip") !== null, "bare bar overflows");
  await frame();
  check(width === MAX_FITTED_COLLAPSED_WIDTH && bar().querySelectorAll(".test-wide-chip").length >= 2, `没有文字但真的超出上限收进「+N」时，岛宽稳在 ${MAX_FITTED_COLLAPSED_WIDTH}px 不塌缩（${width}px）`);

  await act(async () => {
    removeBareLong();
    removeWides.forEach((remove) => remove());
    setExtra(0);
    setScale(1);
    setTodo("整理下周的发布说明");
  });
  await settle(() => width === plain && !bar().querySelector(".island__more-chip"), "scaled bare bar cleaned up");

  const eyesApart = () => {
    const slot = bar().querySelector<HTMLElement>(".island__center-slot");
    if (!slot) return false;
    if (slot.hasAttribute("data-crowded")) return getComputedStyle(slot).visibility === "hidden";
    const center = slot.getBoundingClientRect();
    return [...bar().querySelectorAll<HTMLElement>(".island__collapsed-fit")].every((fit) => {
      const box = fit.getBoundingClientRect();
      return box.right <= center.left || box.left >= center.right;
    });
  };
  const eyesShown = () => eyesApart() && !bar().querySelector(".island__center-slot")!.hasAttribute("data-crowded");
  await act(async () => {
    setTodo(null);
    setEyes(true);
  });
  const removeEyesMonitor = await act(async () => registry.add("island.collapsed/v1", { id: "monitor-bar", hideable: true, component: MonitorChip }, "@test/system-monitor", external));
  for (const scale of [1, 1.5]) {
    await act(async () => setScale(scale));
    for (const cpu of [8, 100]) {
      await act(async () => setCpu(cpu));
      await settle(() => whole(".test-monitor-chip") && eyesShown(), `eyes ${scale} ${cpu}`);
      check(whole(".test-monitor-chip") && eyesShown(), `没有文字、开着中心图案时，${scale} 倍下 CPU 读到 ${cpu}% 收起条跟着变宽，读数完整、眼睛不压在上面（FB-47，${width}px）`);
    }
  }
  await act(async () => setScale(1));
  const removeEyesLong = await act(async () => registry.add("island.collapsed/v1", { id: "eyes-long", component: LongChip }, "@test/z-eyes-long", external));
  await settle(() => bar().querySelector(".island__more-chip") !== null && width === MAX_FITTED_COLLAPSED_WIDTH, "eyes overflow");
  await frame();
  check(width === MAX_FITTED_COLLAPSED_WIDTH && whole(".test-monitor-chip") && eyesApart(), `开着中心图案、项目超出上限收进「+N」时，收起条稳在 ${MAX_FITTED_COLLAPSED_WIDTH}px 不缩成只剩眼睛，眼睛也不压在读数上（FB-47，${width}px）`);
  await act(async () => {
    removeEyesLong();
    removeEyesMonitor();
    setEyes(false);
    setTodo("整理下周的发布说明");
  });
  await settle(() => width === plain && !bar().querySelector(".island__center-slot, .island__more-chip"), "eyes cleaned up");

  await act(async () => setTodo("短"));
  const removeRow = await act(async () => [
    registry.add("island.collapsed/v1", { id: "row-monitor", component: MonitorChip }, "@test/row-monitor", external),
    registry.add("island.collapsed/v1", { id: "row-weather", component: WeatherChip }, "@test/row-weather", external),
    registry.add("island.collapsed/v1", { id: "row-clock", component: () => <span className="test-clock-chip" style={{ ...chipStyle, display: "inline-block", width: 60 }}>19:14</span> }, "@test/row-clock", external),
  ]);
  await settle(() => whole(".test-monitor-chip") && whole(".test-weather-chip") && whole(".test-clock-chip"), "row shown");
  for (let index = 0; index < 6; index += 1) await frame();
  const monitorNode = bar().querySelector(".test-monitor-chip");
  const rowWidths = [width];
  const watchRow = async (frames: number) => {
    for (let index = 0; index < frames; index += 1) {
      await frame();
      if (bar().querySelector(".test-monitor-chip") !== monitorNode) throw new Error(`原有插件项在第 ${index + 1} 帧被卸载重建（${rowWidths.join(" → ")}px）`);
      if (rowWidths[rowWidths.length - 1] !== width) rowWidths.push(width);
    }
  };
  const removeMic = await act(async () => registry.add("island.collapsed/v1", { id: "row-mic", component: () => <span className="test-mic-chip" style={{ ...chipStyle, display: "inline-block", width: 20 }}>●</span> }, "@test/row-mic", external));
  await watchRow(12);
  await settle(() => whole(".test-mic-chip"), "mic shown");
  check(!bar().querySelector(".island__more-chip") && whole(".test-weather-chip") && whole(".test-clock-chip") && whole(".test-monitor-chip"), `文字很短时再加一个 20px 的项，放得下的天气、时间不被收进「+N」（${width}px）`);
  check(rowWidths.every((value, index) => index === 0 || value > rowWidths[index - 1]), `加一项时岛宽只往一个方向变，不先缩后扩（${rowWidths.join(" → ")}px）`);
  const removeRowLong = await act(async () => registry.add("island.collapsed/v1", { id: "row-long", component: LongChip }, "@test/z-row-long", external));
  rowWidths.length = 0;
  rowWidths.push(width);
  await watchRow(12);
  await settle(() => bar().querySelector(".island__more-chip")?.textContent === "+1" && width === MAX_FITTED_COLLAPSED_WIDTH, "row overflow");
  await watchRow(4);
  check(whole(".test-monitor-chip") && whole(".test-weather-chip") && rowWidths.every((value, index) => index === 0 || value > rowWidths[index - 1]), `真的放不下、切到「+N」时，原有的插件项不卸载重建，岛宽一次撑到上限（${rowWidths.join(" → ")}px）`);
  await act(async () => removeRowLong());
  await settle(() => !bar().querySelector(".island__more-chip") && whole(".test-mic-chip"), "row overflow gone");
  await watchRow(4);
  check(bar().querySelector(".test-monitor-chip") === monitorNode, "撤掉放不下的项、退出「+N」时，原有的插件项也不重建");
  await act(async () => {
    removeMic();
    removeRow.forEach((remove) => remove());
    setTodo("整理下周的发布说明");
  });
  await settle(() => width === plain && !bar().querySelector(".island__more-chip"), "row cleaned up");

  await act(async () => setTodo("整理下周的发布说明与回归测试详细核对清单"));
  await frame();
  const barStyle = getComputedStyle(bar());
  const barGap = Number.parseFloat(barStyle.columnGap) || 8;
  const openEl = bar().querySelector<HTMLElement>(".island__open-button")!;
  const openStyle = getComputedStyle(openEl);
  const existingCost = flexBoxes([...bar().children].filter((child) => !isOpenButton(child))).reduce((sum, box) => {
    const itemWidth = boxWidth(box);
    return itemWidth > 0 ? sum + itemWidth + barGap : sum;
  }, 0);
  const fixedNeed = (Number.parseFloat(barStyle.paddingLeft) || 0)
    + (Number.parseFloat(barStyle.paddingRight) || 0)
    + (Number.parseFloat(openStyle.paddingLeft) || 0)
    + (Number.parseFloat(openStyle.paddingRight) || 0)
    + PILL_TEXT_FLOOR
    + existingCost;
  const nearCapWidth = Math.max(40, Math.floor(MAX_FITTED_COLLAPSED_WIDTH - fixedNeed - barGap - 6));
  const removeNearCap = await act(async () => registry.add(
    "island.collapsed/v1",
    { id: "near-cap", component: () => <span className="test-near-cap-chip" style={{ ...chipStyle, display: "inline-block", width: nearCapWidth }}>近满</span> },
    "@test/near-cap",
    external,
  ));
  await settle(() => width === MAX_FITTED_COLLAPSED_WIDTH && bar().clientWidth === MAX_FITTED_COLLAPSED_WIDTH && whole(".test-near-cap-chip"), "near cap item");
  const removeEmpties = await act(async () => [
    registry.add("island.collapsed/v1", { id: "empty-bar-1", component: () => null }, "@test/empty-1", external),
    registry.add("island.collapsed/v1", { id: "empty-bar-2", component: () => null }, "@test/empty-2", external),
  ]);
  await frame();
  check(width === MAX_FITTED_COLLAPSED_WIDTH && !bar().querySelector(".island__more-chip") && whole(".test-near-cap-chip"),
    `接近 ${MAX_FITTED_COLLAPSED_WIDTH}px 上限且存在零宽空白插件项时，不误出「+N」也不触发测量死循环`);
  await act(async () => {
    removeEmpties.forEach((remove) => remove());
    removeNearCap();
    setTodo("整理下周的发布说明");
  });
  await settle(() => width === plain && !bar().querySelector(".island__collapsed-fit, .island__more-chip"), "empty item cleaned up");

  results.textContent = `${messages.join("\n")}\n\nALL PASS (${messages.length})`;
  results.dataset.result = "passed";
}

try {
  await act(async () => {
    createRoot(root).render(<StrictMode><Collapsed /></StrictMode>);
  });
  await runChecks();
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
