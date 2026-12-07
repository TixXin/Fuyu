import {
  MARKDOWN_MESSAGE, NOTCHES, PAGES, SYMBOL_CHAT, agentStatus, deviceAlert, deviceUse, levelChange, mediaTrack, permissionRequest, pluginNotification, qqMessage, questionRequest, trackNotification, wechatMessage,
} from "./actions.mjs";
import { sweep } from "./builtins.mjs";

export function mountLab({
  doc = document,
  fetcher = fetch,
  now = () => Date.now(),
  formatTime = () => new Date().toLocaleTimeString(),
  schedule = (fn, ms) => setTimeout(fn, ms),
} = {}) {
  const log = doc.getElementById("log");
  const statusLine = doc.getElementById("status");
  const groupsRoot = doc.getElementById("groups");
  const refreshButton = doc.getElementById("refresh");

  function note(text, kind = "info") {
    const line = doc.createElement("li");
    line.className = `log__line log__line--${kind}`;
    line.textContent = `${formatTime()}  ${text}`;
    log.prepend(line);
  }

  async function call(method, route, body) {
    const response = await fetcher(`/api/${route}`, {
      method, headers: { "Content-Type": "application/json" }, body: body === undefined ? undefined : JSON.stringify(body),
    });
    const text = await response.text();
    let data = null;
    try { data = JSON.parse(text); } catch { data = text; }
    if (!response.ok) throw new Error(data?.error ?? `HTTP ${response.status}`);
    return data;
  }

  const data = (method, route, body) => call(method, route, body).then((answer) => answer?.data ?? answer);

  function showSweep(rows, done) {
    let table = doc.getElementById("builtins-table");
    if (!table) {
      const section = doc.createElement("section");
      section.className = "group";
      section.innerHTML = '<h2>逐个关掉内置插件</h2><table id="builtins-table" class="sweep"><thead><tr><th>插件</th><th>关掉后还剩</th><th>线程数</th></tr></thead><tbody></tbody></table>';
      groupsRoot.prepend(section);
      table = doc.getElementById("builtins-table");
    }
    const body = table.querySelector("tbody");
    body.replaceChildren(...rows.map((row) => {
      const line = doc.createElement("tr");
      line.dataset.state = row.left.length ? "left" : "clean";
      for (const text of [row.id, row.left.length ? row.left.join("；") : "没有残留", row.threads]) {
        const cell = doc.createElement("td");
        cell.textContent = text;
        line.append(cell);
      }
      return line;
    }));
    table.dataset.done = String(done);
  }

  async function sweepBuiltins() {
    const rows = [];
    note("开始逐个关掉内置插件，每个约 5 秒…");
    await sweep(data, { onRow: (row) => { rows.push(row); showSweep(rows, false); } });
    showSweep(rows, true);
    const left = rows.filter((row) => row.left.length).length;
    note(`核对完 ${rows.length} 个内置插件，${left} 个关掉后还有残留`, left ? "error" : "ok");
  }

  const emit = (event) => call("POST", "island/emit", event);
  const action = (body) => call("POST", "island/action", body);
  const agent = (phase) => call("PUT", "agent-status/lab", agentStatus(phase));
  const media = (preset) => call("PUT", "island/media", mediaTrack(preset));
  const devices = (camera, microphone) => call("PUT", "island/device-use", deviceUse(camera, microphone));

  function approval(kind, body) {
    note(`已向岛发起${kind === "question" ? "提问" : "审批"}，等你在岛上回答…`);
    return call("POST", `approval/${kind}`, body).then((answer) => {
      if (answer && typeof answer === "object" && Object.keys(answer).length === 0) {
        note("岛没有接这个请求：设置里的 Agent 审批没开（或这类请求交还给终端处理）", "error");
        return;
      }
      note(`岛上的回答：${JSON.stringify(answer)}`, "ok");
    });
  }

  const GROUPS = [
    ["刘海", [
      ["不模拟刘海（用屏幕真实的）", () => call("DELETE", "island/notch")],
      ...NOTCHES.map(({ label, width, height }) => [label, () => call("PUT", "island/notch", { width, height })]),
    ]],
    ["吸附边", [
      ["顶边", () => call("PUT", "island/edge", { edge: "top" })],
      ["底边", () => call("PUT", "island/edge", { edge: "bottom" })],
      ["左侧竖向岛", () => call("PUT", "island/edge", { edge: "left" })],
      ["右侧竖向岛", () => call("PUT", "island/edge", { edge: "right" })],
    ]],
    ["岛", [
      ...PAGES.map(([page, label]) => [`展开：${label}`, () => action({ action: "open", page })]),
      ["收起", () => action({ action: "collapse" })],
      ["贴边收起", () => action({ action: "tuck" })],
      ["从贴边弹出", () => action({ action: "reveal" })],
    ]],
    ["音乐与歌词", [
      ["播放中文歌（带歌词）", () => media("chinese")],
      ["播放英文歌（逐字 + 翻译）", () => media("bilingual")],
      ["暂停播放", () => media("paused")],
      ["播放无歌词曲目", () => media("plain")],
      ["清除假音乐（回到真实播放）", () => call("DELETE", "island/media")],
    ]],
    ["摄像头 / 麦克风", [
      ["摄像头使用中（FaceTime）", () => devices(["FaceTime"], [])],
      ["麦克风使用中（Discord）", () => devices([], ["Discord"])],
      ["摄像头 + 麦克风（Zoom）", () => devices(["Zoom"], ["Zoom"])],
      ["清除占用（回到真实检测）", () => call("DELETE", "island/device-use")],
    ]],
    ["消息", [
      ["QQ 消息", () => emit(qqMessage(now()))],
      ["QQ Markdown 表格", () => emit(qqMessage(now(), "榜单机器人", MARKDOWN_MESSAGE))],
      ["QQ 带符号的日常消息", () => emit(qqMessage(now(), "小王", SYMBOL_CHAT))],
      ["微信消息", () => emit(wechatMessage(now()))],
      ["插件通知（一行）", () => emit(pluginNotification("inline"))],
      ["插件通知（卡片）", () => emit(pluginNotification("card"))],
      ["换歌提示", () => emit(trackNotification())],
    ]],
    ["系统", [
      ["音量 45%", () => emit(levelChange("volume", 0.45))],
      ["静音", () => emit(levelChange("volume", 0.45, true))],
      ["亮度 70%", () => emit(levelChange("brightness", 0.7))],
      ["耳机连上", () => emit(deviceAlert({ kind: "audioConnected", name: "AirPods Pro", device: "headphones", battery: 80 }))],
      ["耳机断开", () => emit(deviceAlert({ kind: "audioDisconnected", name: "AirPods Pro", device: "headphones" }))],
      ["耳机电量低", () => emit(deviceAlert({ kind: "batteryLow", name: "AirPods Pro", battery: 10 }))],
      ["接上电源", () => emit(deviceAlert({ kind: "powerConnected", battery: 42 }))],
    ]],
    ["Agent", [
      ["运行中", () => agent("running")],
      ["等你确认", () => agent("waiting")],
      ["完成", () => agent("completed")],
      ["失败", () => agent("failed")],
      ["清除", () => call("DELETE", "agent-status/lab")],
      ["Claude 审批（Bash）", () => approval("claude", permissionRequest(now()))],
      ["Codex 审批", () => approval("codex", permissionRequest(now(), "codex"))],
      ["Claude 提问", () => approval("question", questionRequest(now()))],
    ]],
    ["内置插件", [
      ["逐个关掉内置插件并核对", sweepBuiltins],
    ]],
    ["场景", [
      ["刘海 + 消息 + Agent 一起来", async () => {
        await call("PUT", "island/notch", NOTCHES[0]);
        await agent("running");
        await emit(wechatMessage(now()));
      }],
      ["刘海 + 音乐歌词 + 摄像头", async () => {
        await call("PUT", "island/notch", NOTCHES[0]);
        await media("chinese");
        await devices(["FaceTime"], ["FaceTime"]);
      }],
      ["侧边 + 消息气泡 + 音量", async () => {
        await call("PUT", "island/edge", { edge: "left" });
        await agent("running");
        await emit(qqMessage(now()));
        schedule(() => void emit(levelChange("volume", 0.45)), 4500);
      }],
      ["复原", async () => {
        await call("PUT", "island/edge", { edge: "top" });
        await call("DELETE", "island/notch");
        await call("DELETE", "island/media");
        await call("DELETE", "island/device-use");
        await call("DELETE", "agent-status/lab");
        await action({ action: "collapse" });
      }],
    ]],
  ];

  groupsRoot.replaceChildren();
  for (const [title, items] of GROUPS) {
    const section = doc.createElement("section");
    section.className = "group";
    const heading = doc.createElement("h2");
    heading.textContent = title;
    section.append(heading);
    const row = doc.createElement("div");
    row.className = "group__buttons";
    for (const [label, run] of items) {
      const button = doc.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.addEventListener("click", () => {
        Promise.resolve(run()).then(() => note(label, "ok")).catch((error) => note(`${label}：${error.message}`, "error"));
      });
      row.append(button);
    }
    section.append(row);
    groupsRoot.append(section);
  }

  async function refreshStatus() {
    const status = await call("GET", "status").catch((error) => ({ error: error.message }));
    const lab = status.lab ?? {};
    const problems = [];
    if (status.error) problems.push(status.error);
    else if (!lab.found) problems.push("找不到 island-lab.json：先跑 pnpm tauri dev（正式版不开实验台端口）");
    else if (!lab.reachable) problems.push("连不上开发版的岛：pnpm tauri dev 在运行吗？改过 Rust 的话等它重新编译完");
    if (!status.approval?.found) problems.push("找不到审批端口，审批和提问按钮用不了");
    statusLine.textContent = problems.length ? problems.join("；") : "已连上正在运行的开发版岛。";
    statusLine.dataset.state = problems.length ? "warn" : "ok";
  }

  const onRefresh = () => {
    void refreshStatus();
  };
  refreshButton.addEventListener("click", onRefresh);
  const initialStatus = refreshStatus();
  return { refreshStatus, initialStatus, dispose: () => refreshButton.removeEventListener("click", onRefresh) };
}

if (typeof document !== "undefined" && document.getElementById("groups") && !document.documentElement.dataset.labManualMount) {
  mountLab();
}
