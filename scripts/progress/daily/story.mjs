import { M0, MODULES, OTHER, PLUGINS, STATUS_LINE, STEPS } from "./names.mjs";

const DAY = 86_400_000;
const beijing = (time) => new Date(time + 8 * 3_600_000).toISOString();

export const beijingDate = (time) => beijing(time).slice(0, 10).replaceAll("-", "");
export const beijingClock = (time) => beijing(time).slice(11, 16);
export const plain = (count) => count.toLocaleString("en-US");
export const short = (count) => (count >= 10_000 ? `${(count / 10_000).toFixed(1)} 万` : plain(count));

export function longDate(date) {
  return `${Number(date.slice(4, 6))} 月 ${Number(date.slice(6, 8))} 日`;
}

function ranked(counts) {
  return [...MODULES, OTHER].map(({ key, name }) => ({ key, name, count: counts[key] ?? 0 })).filter(({ count }) => count > 0).sort((a, b) => b.count - a.count);
}

const dayStart = (date) => Date.UTC(date.slice(0, 4), date.slice(4, 6) - 1, date.slice(6, 8));

function progress(checks) {
  return [
    ...Object.entries(PLUGINS).map(([id, { name }]) => ({ name, kind: "插件", ...checks[`plugin:${id}`] })),
    ...MODULES.map(({ key, name }) => ({ name, kind: "模块", ...checks[key] })),
  ].filter(({ total }) => total > 0);
}

const ticked = ({ checks }) => Object.values(checks).reduce((sum, { done }) => sum + done, 0);

export function buildStory({ now, before, added, date }) {
  const known = (ids) => ids.filter((id) => Object.hasOwn(PLUGINS, id));
  const counts = {};
  for (const { module } of added) counts[module] = (counts[module] ?? 0) + 1;
  const inState = (facts, state) => facts.m0.filter((item) => item.state === state).map(({ id }) => id);
  const concluded = (facts) => facts.m0.filter(({ state }) => state !== "running").length;
  const first = Math.min(...now.commits.map(({ time }) => time));
  const steps = STEPS.map(({ key, name, batches }) => {
    if (key === "M0") return { key, name, on: true, note: `${concluded(now)}/12 有结论` };
    const planned = Object.entries(PLUGINS).filter(([, { step }]) => step === key).map(([id]) => id);
    if (planned.length) {
      const started = planned.filter((id) => now.plugins.includes(id)).length;
      return { key, name, on: started > 0, note: `${started}/${planned.length} 已动工` };
    }
    const size = (batches ?? []).reduce((sum, batch) => sum + now.plan.batches[batch], 0);
    return { key, name, on: false, note: size ? `${size} 个插件` : "" };
  });
  return {
    date,
    day: Math.round((dayStart(date) - dayStart(beijingDate(first))) / DAY) + 1,
    commit: now.commit,
    commits: { total: now.commits.length, added: added.length },
    lines: { total: now.lineTotal, added: now.lineTotal - before.lineTotal },
    tests: { total: now.tests, added: now.tests - before.tests },
    plugins: { total: now.plugins.length, planned: now.plan.total, added: now.plugins.filter((id) => !before.plugins.includes(id)).length },
    newPlugins: known(now.plugins.filter((id) => !before.plugins.includes(id))).map((id) => PLUGINS[id].name),
    busy: ranked(counts),
    where: ranked(now.lines),
    steps,
    progress: progress(now.checks),
    ticked: ticked(now) - ticked(before),
    m0: { concluded: concluded(now), added: concluded(now) - concluded(before), groups: Object.fromEntries(["passed", "concluded", "running"].map((state) => [state, inState(now, state).map((id) => M0[id])])) },
    island: now.island,
  };
}

function increments({ commits, lines, tests }) {
  return [
    commits.added > 0 && `${plain(commits.added)} 次提交`,
    lines.added > 0 && `${short(lines.added)}${lines.added >= 10_000 ? "" : " "}行代码`,
    tests.added > 0 && `${plain(tests.added)} 个测试`,
  ].filter(Boolean);
}

export function caption(story, limit = 200) {
  const more = increments(story);
  const { newPlugins, m0, busy, commits, ticked: checked } = story;
  const top = busy.filter(({ key }) => key !== OTHER.key).slice(0, 2).map(({ name }) => name);
  const sentences = [
    { text: `浮屿 Rust 重构日报，${longDate(story.date)}，开工第 ${story.day} 天。`, keep: true },
    { text: more.length ? `比上次多了 ${more.join("、")}。` : "今天没有新提交。", keep: true },
    newPlugins.length && { text: `新动工的插件：${newPlugins.join("、")}。` },
    checked > 0 && { text: `行为清单又做完 ${checked} 条。` },
    m0.added > 0 && { text: `M0 又有 ${m0.added} 个难点出了结论。` },
    commits.added > 0 && top.length && { text: `这次改得最多的是${top.join("和")}。` },
    { text: m0.concluded < 12 ? `M0 的 12 个难点还剩 ${12 - m0.concluded} 个没量完。` : "M0 的 12 个难点都有结论了。" },
    { text: `${STATUS_LINE}。`, keep: true },
  ].filter(Boolean);
  while (sentences.map(({ text }) => text).join("").length > limit) {
    const drop = sentences.findLastIndex(({ keep }) => !keep);
    if (drop < 0) break;
    sentences.splice(drop, 1);
  }
  return sentences.map(({ text }) => text).join("");
}
