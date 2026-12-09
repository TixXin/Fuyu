import { act } from "react";

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(ready: () => unknown, limit = 2000) {
  for (let spent = 0; !ready() && spent < limit; spent += 50) await act(async () => { await wait(50); });
  return Boolean(ready());
}

export async function checkCostBreakdown(check: (condition: unknown, message: string) => void) {
  const root = () => document.querySelector<HTMLElement>("[data-cost-breakdown]");
  check(await until(root), "花费估算分组显示总览/按项目/按模型拆分卡片");
  const button = (label: string) => [...(root()?.querySelectorAll<HTMLButtonElement>(".settings-choice__option") ?? [])]
    .find((node) => node.textContent === label);
  const rows = () => [...(root()?.querySelectorAll<HTMLElement>(".agent-cost-breakdown__row") ?? [])];
  const names = () => rows().map((row) => row.querySelector<HTMLElement>(".agent-cost-breakdown__name")?.textContent ?? "");

  check(root()?.querySelector("[data-cost-tab='overview'][data-cost-period='day']"), "默认展示今日总览");
  check(names().join() === "Claude Code,Codex", `今日总览按花费降序列出各家：${names().join()}`);

  await act(async () => { button("按项目")?.click(); });
  check(await until(() => root()?.querySelector("[data-cost-tab='project']")), "切到按项目排行");
  check(names()[0] === "fuyu", `今日按项目第一名是花费最高的 fuyu：${names().join()}`);
  const longName = rows().map((row) => row.querySelector<HTMLElement>(".agent-cost-breakdown__name"))
    .find((node) => (node?.textContent?.length ?? 0) > 30);
  const rootRect = root()!.getBoundingClientRect();
  const rowNoOverflow = rows().every((row) => row.getBoundingClientRect().right <= rootRect.right + 1);
  check(Boolean(longName) && rowNoOverflow, "长项目名省略截断且整行不横向溢出");

  await act(async () => { button("本周")?.click(); });
  check(await until(() => root()?.querySelector("[data-cost-tab='project'][data-cost-period='week']")), "按项目可切到本周");
  check(names().length === 3 && names().includes("legacy-archive"), `本周包含仅本周有花费的项目：${names().join()}`);

  await act(async () => { button("按模型")?.click(); });
  check(await until(() => root()?.querySelector("[data-cost-tab='model'][data-cost-period='week']")), "切到按模型排行");
  check(names()[0] === "claude-opus-5-5" && names().includes("gpt-5.6-terra"), `按模型列出 Claude 与 Codex 模型排行：${names().join()}`);
}
