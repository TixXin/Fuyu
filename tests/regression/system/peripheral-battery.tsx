import { act, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider, useLocale, type LocaleCode } from "../../../src/desktop/ui/i18n";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
localStorage.clear();

const NAME = "Wireless Mouse MX Master 3S for Business";
const asleep = { id: "slot-1", name: NAME, kind: "mouse", battery: 8, lastSeenMinutes: 180 };
const dozing = { id: "slot-2", name: "MX Keys", kind: "keyboard", battery: 40, lastSeenMinutes: 15 };
const awake = { id: "bt", name: "WH-1000XM5", kind: "headphones", battery: 72 };
let list: object[] = [asleep, dozing, awake];
mockIPC((command) => {
  if (command === "get_peripheral_batteries") return list;
  return command === "get_bluetooth_battery_access" ? "unsupported" : null;
}, { shouldMockEvents: true });
const { PeripheralBatteryWidget } = await import("../../../src/desktop/ui/features/peripheral-battery/PeripheralBatteryWidget");
const { PeripheralBatteryChip } = await import("../../../src/desktop/ui/features/peripheral-battery/PeripheralBatteryChip");

const results = document.getElementById("results")!;
const page = document.getElementById("page")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const rows = () => [...page.querySelectorAll<HTMLElement>(".peripheral-battery__row")];
const measured = () => [...page.querySelectorAll<HTMLElement>(".island-widget__body, .peripheral-battery__row")].map((item) => `${item.className.replace(/.*__/, "")} 底边 ${Math.round(item.getBoundingClientRect().bottom)}`).join("，");
const chip = () => page.querySelector<HTMLElement>(".peripheral-battery-chip");
const inside = (element: Element) => {
  const cell = page.querySelector(".island-widget__body")!.getBoundingClientRect();
  const box = element.getBoundingClientRect();
  return box.width > 0 && box.left >= cell.left - 0.5 && box.right <= cell.right + 0.5 && box.bottom <= cell.bottom + 0.5;
};

function LocaleBridge() {
  const { setLocale } = useLocale();
  useEffect(() => { changeLocale = setLocale; }, [setLocale]);
  return null;
}

let changeLocale: (locale: LocaleCode) => void = () => {};
let root: Root | null = null;
async function show(language: LocaleCode) {
  await act(async () => root?.unmount());
  root = createRoot(page);
  await act(async () => root!.render(<I18nProvider><LocaleBridge /><div className="cell"><PeripheralBatteryWidget /></div><PeripheralBatteryChip /></I18nProvider>));
  await act(async () => changeLocale(language));
  await until(() => rows().length > 0);
}

async function checkList(language: LocaleCode, hours: string, minutes: string) {
  await show(language);
  const [third, first, second] = rows();
  check(first?.textContent?.includes(hours) && second?.textContent?.includes(minutes), `${language}：没应答的设备写着「上次」和大约多久前（${first?.textContent} / ${second?.textContent}）`);
  check(third?.textContent === "WH-1000XM572%", `${language}：正在用的设备不写，排在前面`);
  const texts = [...page.querySelectorAll(".peripheral-battery__last, .peripheral-battery__level")];
  check(texts.every((text) => inside(text) && text.scrollWidth <= text.clientWidth + 1), `${language}：120 像素见方的小组件里三个设备都放得下，不溢出、不截断（${measured()}）`);
  check(first?.title.includes(hours), `${language}：悬停说明里也有`);
}

try {
  await checkList("en", "Last: 3 h ago", "Last: 15 min ago");
  await checkList("zh-CN", "上次：3 小时前", "上次：15 分钟前");
  check(chip()?.textContent === "40%", `收起的岛跳过 3 小时没应答的 8%，显示其余里最低的（${chip()?.textContent}）`);
  list = [asleep];
  await show("zh-CN");
  check(rows().length === 1 && !chip(), "只剩很久没应答的设备时，收起的岛不显示，列表里还有");
  list = [asleep, awake];
  await show("zh-CN");
  check(rows()[0]?.querySelector(".peripheral-battery__bar")?.getBoundingClientRect().height === 3 && rows()[1]?.querySelector(".peripheral-battery__last"), "两个设备时正在用的那个还有电量条");
  list = [asleep, dozing, awake];
  await show("zh-CN");
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
