# 岛屿实验台

一个本地网页，点按钮就能让**正在运行的开发版岛**（`pnpm tauri dev`）做出各种动作：模拟刘海、吸附边、展开到某一页、收起、贴边，模拟音乐播放与同步歌词、摄像头/麦克风占用，弹出 QQ / 微信 / 插件消息、音量和设备提醒，点亮 Agent 状态，发起真的 Agent 审批和提问。改界面时不用等真的消息、真的播放器和摄像头占用，也不用找一台有刘海的 Mac。任务 D36。

## 用法

1. 跑起开发版：`pnpm tauri dev`。开发版启动时会自己开一个只给实验台用的端口（优先 39281），把端口和令牌写进岛数据目录下的 `island-lab.json`；不用打开本地接口插件，也不用开「允许修改」。正式版不开这个端口。
2. 另开一个终端：`pnpm lab`，打开 <http://127.0.0.1:5199/>（端口可用环境变量 `ISLAND_LAB_PORT` 改）。
3. 想试审批和提问，在岛的设置里打开 **Agent 审批**；没开时页面记录里会写「岛没有接这个请求」。

页面顶上一行写着连没连上开发版的岛。右边是每次点击的结果。

## 按钮做了什么

| 一组 | 怎么做到的 | 走的是真流程吗 |
|---|---|---|
| 刘海 | `PUT /v1/dev/island/notch` 让 Rust 端把刘海当成指定的宽高（`DELETE` 取消，回到屏幕真实的刘海）；岛的窗口、点击判定、收起都按这个尺寸走，外接屏和 Windows 上也能试 | 窗口和界面是真的，刘海是假的 |
| 吸附边 | `PUT /v1/dev/island/edge` 把岛吸附到顶边、底边或左右侧边 | 是 |
| 岛 | `POST /v1/dev/island/action`：展开到某页、收起、贴边收起、弹出，和点岛、按快捷键调用的是同一组函数 | 是 |
| 音乐与歌词 | `PUT /v1/dev/island/media`（`DELETE` 取消）在开发版里覆盖 `media_control` 的播放状态、进度推进、音频电平与播放控制，并同步覆盖 `lyrics` 的歌词与双语翻译，立即发 `media-session-changed` 通知岛刷新；内置中文同步歌词、英文逐字卡拉 OK + 中文翻译、暂停和无歌词四组样例（带内置 SVG 封面，离线可用） | 岛的音乐页、波形、控制按钮和歌词渲染是真的，播放器和歌词源是假的 |
| 摄像头 / 麦克风 | `PUT /v1/dev/island/device-use`（`DELETE` 取消）在开发版里覆盖 `device_use` 返回的占用应用列表（仅摄像头、仅麦克风、双占用或恢复真实检测），岛的下一次轮询（2 秒内）就会亮起或熄灭指示点 | 岛上的摄像头/麦克风指示和隐私入口是真的，设备占用列表是假的 |
| 消息、系统 | `POST /v1/dev/island/emit` 把事件原样发给岛，载荷和真后端发的一样。插件通知和换歌提示例外（E66.16）：事件 `plugin-notification` 不再原样发出，而是交给岛的 `notify` 动作，和插件发提示走同一个入口；岛这时不收提示（展开着、没挂上消息功能）就回 503 | 跳过了抓消息、读音量的原生代码，只测岛的界面；「QQ Markdown 表格」「QQ 带符号的日常消息」用来看消息卡片的 Markdown 显示（C143）：前者应按表格显示、折起后有「展开全文」，后者应和普通文字一样；换歌提示的封面、软件名和图标取的是岛当时真实的播放状态 |
| Agent 状态 | `PUT /v1/agent-status/lab`，和本地接口的同一套逻辑，来源记作 `island-lab/lab`；带机器名「实验台」，所以在 Agent 页上单独列一组，开着很多真会话时也看得见 | 是 |
| 审批、提问 | 像 Claude Code / Codex 的 hook 一样往岛的审批端口发请求，等你在岛上点允许 / 拒绝 / 选项，页面记录里显示岛的回答 | 是，从头到尾 |
| 内置插件 | 「逐个关掉内置插件并核对」：经 `PUT /v1/dev/builtins/<id>` 逐个关掉能关的内置插件（和设置里的开关是同一个命令），等一会再读 `GET /v1/dev/builtins`（开关表、宿主的状态和用量、各窗口的插槽项 / 监听 / 命令 / 服务），列出关掉后还留着的东西和进程线程数的变化，然后打开回去。核对的规则见 [内置插件](../architecture/plugins/v3-builtins.md)「三层检查」 | 是 |

## 实现

- `scripts/island-lab/`：`server.mjs` 是一个只监听 127.0.0.1 的小服务，送出网页，并把按钮的请求转给岛：从 `island-lab.json`、`agent-approval.json`（先找岛的数据目录，再找应用数据目录）读端口和令牌，转发时不带 `Origin`。它只认自己那几条路径，也只接受来自本页面的请求，别的网页不能借它往岛上发东西。`actions.mjs` 是各按钮的载荷（含音乐与歌词、摄像头/麦克风样例），`lab.mjs` 导出 `mountLab` 画按钮并管理状态与日志，`builtins.mjs` 是逐个关内置插件的流程和残留判断；线程数由 `server.mjs` 按岛的 pid 现查（macOS `ps -M`、Windows PowerShell、Linux `/proc`）。
- Rust：`local_api/lab.rs` 是开发版专用的监听（`#[cfg(debug_assertions)]`），只接 `/v1/health`、`/v1/dev/island/*`、`/v1/dev/builtins`（E36.3.27，读诊断和开关内置插件，诊断在 `plugin_kernel/diagnostics.rs`）和 `/v1/agent-status/*`，令牌每次启动重新生成；`local_api/dev_island.rs`（路由在内核的同名文件，同样只在开发版编译）处理 `emit`、`action`、`notch`、`edge`、`media`、`device-use`、`window`（关掉或重建岛窗口，网页上没有按钮）七条 `/v1/dev/island/*` 路径，本地接口在开发版里也认（正式版 404）。刘海覆盖在 `island/notch.rs`，假音乐在 `media_control/dev_override.rs`，假歌词在 `lyrics/mod.rs`，假摄像头/麦克风占用在 `device_use/dev_override.rs`（Windows 和 macOS 共用）。
- 前端：`features/plugin-kernel/island-bridge/devIsland.ts` 处理 `emit` 和 `action`，只在开发版里接上（`import.meta.env.DEV`）；同目录的 `useDevIslandActions.ts` 把动作交给岛。
- 测试：`tests/scripts/regression/island-lab.test.mjs`（转发白名单、配置位置、载荷格式、逐个关插件逻辑），`tests/regression/island/island-lab.html`（实验台网页交互与日志回归页），`local_api/tests.rs`、`media_control/dev_override.rs`、`device_use/dev_override.rs`、`lyrics/mod.rs` 的 Rust 单测。

## 还没有的

- 浏览器里不连岛、纯模拟的版本：没做，需要时可以复用 `src/video/` 的假后端。
