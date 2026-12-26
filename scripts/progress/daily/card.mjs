import { STATUS_LINE } from "./names.mjs";
import { beijingClock, longDate, plain, short } from "./story.mjs";

const STYLE = `
*{box-sizing:border-box;margin:0}
body{width:1080px;background:#f9f9f9;color:#191919;font-family:"Segoe UI","Microsoft YaHei UI","Microsoft YaHei","PingFang SC",system-ui,sans-serif;padding:56px 48px 40px;font-size:24px;line-height:1.45}
h1{font-size:52px;line-height:1.2;font-weight:700}
.sub{color:#666;margin-top:10px}
section{background:#fff;border:1px solid rgba(11,11,11,.1);border-radius:20px;padding:30px 32px;margin-top:24px}
h2{font-size:30px;font-weight:650}
.note{color:#666;font-size:22px;margin-top:4px}
.road{display:grid;grid-template-columns:repeat(7,1fr);gap:8px;margin-top:26px}
.step i{display:block;height:10px;border-radius:5px;background:#e7e7e7;margin-bottom:14px}
.step.on i{background:#257de0}
.step b{font-size:26px}
.step p{font-size:20px;color:#666;line-height:1.35}
.step.on p{color:#191919}
.tiles{display:grid;grid-template-columns:repeat(4,1fr);gap:16px;margin-top:24px}
.tile{background:#fff;border:1px solid rgba(11,11,11,.1);border-radius:20px;padding:22px 24px}
.tile span,.tile small{color:#666;font-size:22px}
.tile b{display:block;font-size:44px;font-weight:650;line-height:1.25;white-space:nowrap}
.groups{display:grid;grid-template-columns:repeat(3,1fr);gap:24px;margin-top:22px}
.groups h3{font-size:24px;font-weight:650;display:flex;align-items:center;gap:10px;padding-bottom:12px;border-bottom:1px solid #e7e7e7;margin-bottom:12px}
.groups ul{padding:0}
.groups li{list-style:none;font-size:22px;padding:5px 0}
.mark{width:28px;height:28px;border-radius:50%;display:inline-grid;place-items:center;font-size:18px;color:#fff;flex:none}
.bars{margin-top:20px}
.bar{display:grid;grid-template-columns:190px 1fr;align-items:center;height:42px;font-size:22px}
.bar div{display:flex;align-items:center;gap:12px;border-left:1px solid #c2c2c2;height:42px}
.bar i{height:22px;background:#257de0;border-radius:0 4px 4px 0}
.bar b{font-weight:500;font-variant-numeric:tabular-nums}
.meter{flex:1;max-width:620px;height:14px;border-radius:7px;background:#cce3fd;overflow:hidden}
.meter i{display:block;height:14px;border-radius:7px}
.kind{font-size:22px;color:#666;margin-top:18px}
.split{display:flex;gap:2px;margin-top:20px}
.split div{height:28px;border-radius:4px;min-width:4px}
.legend{display:flex;gap:32px;margin-top:14px;font-size:22px}
.legend i{display:inline-block;width:16px;height:16px;border-radius:4px;margin-right:9px}
footer{color:#666;font-size:20px;margin-top:26px}
`;

const GROUPS = [
  { key: "passed", title: "Windows 已过", mark: "✓", color: "#0aac23" },
  { key: "concluded", title: "有结论，要收尾", mark: "↻", color: "#257de0" },
  { key: "running", title: "还没量完", mark: "…", color: "#767676" },
];

const escape = (text) => String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const signed = (count) => (count > 0 ? `比上次 +${plain(count)}` : count < 0 ? `比上次 −${plain(-count)}` : "和上次一样");

function tile(title, value, note) {
  return `<div class="tile"><span>${title}</span><b>${value}</b><small>${note}</small></div>`;
}

function bars(rows) {
  const top = Math.max(...rows.map(({ count }) => count));
  return `<div class="bars">${rows.map(({ name, count }) => `<div class="bar"><span>${escape(name)}</span><div><i style="width:${Math.max(4, Math.round((count / top) * 620))}px"></i><b>${plain(count)}</b></div></div>`).join("")}</div>`;
}

function meters(rows) {
  return ["插件", "模块"].map((kind) => {
    const own = rows.filter((row) => row.kind === kind);
    return own.length ? `<p class="kind">${kind}</p>${own.map(({ name, done, total }) => `<div class="bar"><span>${escape(name)}</span><div style="border:0"><span class="meter"><i style="width:${(done / total) * 100}%"></i></span><b>${done}/${total}</b></div></div>`).join("")}` : "";
  }).join("");
}

function section(title, note, body) {
  return `<section><h2>${title}</h2>${note ? `<p class="note">${note}</p>` : ""}${body}</section>`;
}

function island({ total, moved, later, missing }) {
  const parts = [["已搬", moved, "#257de0"], ["还差", missing, "#f47230"], ["M1 不搬（以后再做，或新版不适用）", later, "#d9d9d9"]].filter(([, count]) => count > 0);
  const split = `<div class="split">${parts.map(([, count, color]) => `<div style="flex:${count};background:${color}"></div>`).join("")}</div>`;
  const legend = `<div class="legend">${parts.map(([name, count, color]) => `<span><i style="background:${color}"></i>${name} ${plain(count)}</span>`).join("")}</div>`;
  return section(`岛的旧测试：M1 要搬的 ${plain(moved + missing)} 条，搬了 ${plain(moved)} 条`, `旧版共 ${plain(total)} 条，用来保证新岛的行为和旧岛一致`, split + legend);
}

export function renderCard(story, at) {
  const { commits, lines, tests, plugins, m0, busy, where, steps, progress } = story;
  const road = steps.map(({ key, name, on, note }) => `<div class="step${on ? " on" : ""}"><i></i><b>${key}</b><p>${name}<br>${note}</p></div>`).join("");
  const groups = GROUPS.map(({ key, title, mark, color }) => ({ title, mark, color, items: m0.groups[key] })).filter(({ items }) => items.length)
    .map(({ title, mark, color, items }) => `<div><h3><span class="mark" style="background:${color}">${mark}</span>${title} ${items.length}</h3><ul>${items.map((item) => `<li>${escape(item)}</li>`).join("")}</ul></div>`).join("");
  return `<!DOCTYPE html><html lang="zh-CN"><head><meta charset="utf-8"><title>浮屿 Rust 重构日报</title><style>${STYLE}</style></head><body>
<h1>浮屿 Rust 全面重构 · 日报</h1>
<p class="sub">${longDate(story.date)}，开工第 ${story.day} 天。${STATUS_LINE}</p>
<div class="tiles">${[
    tile("新写的代码", `${short(lines.total)}${lines.total >= 10_000 ? "" : " "}行`, signed(lines.added)),
    tile("代码提交", `${plain(commits.total)} 次`, signed(commits.added)),
    tile("写好的测试", `${plain(tests.total)} 个`, signed(tests.added)),
    tile("动工的插件", `${plugins.total}/${plugins.planned}`, signed(plugins.added)),
  ].join("")}</div>
${busy.length ? section("这次改了哪里", "比上次多的提交，按模块分", bars(busy)) : ""}
${section("走到哪一步", "", `<div class="road">${road}</div>`)}
${progress.length ? section("做到哪了", "按行为清单数，做到并验过才算一条，写了还没验的不算。清单还会加长", meters(progress)) : ""}
${section(`M0：12 个难点，${m0.concluded} 个有结论`, "先做小样试清楚没把握的事，再往下铺", `<div class="groups">${groups}</div>`)}
${section("代码都写在哪", "按模块统计的 Rust 行数，含测试。行数只看投入，不等于完成度", bars(where))}
${story.island ? island(story.island) : ""}
<footer>数据截至北京时间 ${longDate(story.date)} ${beijingClock(at)}，取自新版仓库提交 ${story.commit.slice(0, 9)}。测试数是写了多少，不是通过多少</footer>
<script>document.documentElement.dataset.height = Math.ceil(document.body.getBoundingClientRect().height)</script>
</body></html>
`;
}
