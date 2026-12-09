# 「需要你」任务真机实测分类表

> 分类日期：2026-12-07（会话 `win-agy-10`，基于本机 `pnpm tasks`「需要你」全量 **50 项**：36 项 `needs: user` + 14 项 `status: 待用户确认`）。
> 分类规则（用户 2026-12-07 定）：所有测试含真机实测都交由 AI 完成；只有**密码 / 钥匙串 / UAC、付款、代发真实消息、办账号、装软件审批、产品拍板、物理硬件（双屏 / 触控板手感 / 人眼确认）或外部用户日志**才归 C 类由用户本人处理。
>
> **本机 Windows（`winrel` / `Tixxin-Computer`）实测核查基线**：
> - 显示器：单屏 `3072×1728`（无副屏，无法测多屏不同 DPI）
> - OCR 语言包：仅 `zh-cn`（无英语 OCR 包）
> - 已装相关软件：`Antigravity 2.38.0`（`agy`）、`Cursor`、`Visual Studio Code`、`Claude Code`（`claude`，第三方代理）、`GitHub Copilot`、`Windows Terminal`、`QQ`、`微信`、`网易云音乐`、`汽水音乐`、`Chrome`、`Edge`、`PowerToys`、`Obsidian`、`Docker`、`Tailscale`、`Fuyu`
> - 未装软件：`WorkBuddy`、`Claude Desktop`、`飞牛音乐 (xtMusic)`、`foobar2000`、`Apple Music`、`QQ 音乐`、`酷狗`、`Spotify`、`Excel`、`WPS`、`Telegram`、`Discord`、`WhatsApp`、`TIM`、`飞书`、`钉钉`、`企业微信`、`OBS`、网盘客户端（坚果云 / OneDrive / Nextcloud）
> - **Mac `beta.10` 说明**：早于 `760ba52d2` 的旧发布包（beta.9 及更早）用临时 `FUYU_HOME` 启动会改写本机全局 agent 钩子，凡涉及发布包测 agent / 临时 `FUYU_HOME` 的均注明「等 beta.10（或用含 `760ba52d2` 的本地 `build:exe`）」。

## 总览

| 分类 | 数量 | 说明 |
|---|---:|---|
| **A：AI 在 Windows（`winrel`）现在就能测** | 14 | 所需软件已装，按真机规矩持 `island-win.lock` 可直接排队执行（双端项同时注明 Mac 侧归 B 或残余硬件项归 C） |
| **B：AI 在 Mac 上能测** | 12 | 持 `island-mac.lock` 用 `orca computer` 执行（注：`G1.6`/`G1.32` 曾受钥匙串弹窗挡屏，需确保已放行） |
| **C：必须用户本人** | 24 | 含未装软件需批准（9）、产品决策拍板（4）、真实账号/密码/付款/收款（6）、物理硬件/人眼/外部日志（5） |
| **合计** | **50** | 覆盖 `pnpm tasks`「需要你」全部 50 项（较盘点前新增 4 项） |

---

## A 类：AI 在 Windows（`winrel`）现在就能测（14 项）

| 编号 | 平台 | 需要什么 | 预计多久 | 要不要岛锁 | 备注（含双端/残余说明） |
|---|---|---|---|---|---|
| A11（#676） | Win + Mac | `Antigravity 2.38.0`（已装）、本地 `fuyu.exe` | 10m | 要（`island-win.lock`） | Win 侧可全测；Mac 侧激活 `Antigravity IDE.app` 交 B 顺带补（本地 `build:exe`，不必等 beta.10） |
| B82（#909） | Win + Mac | `Cursor`（已装）、本地 `fuyu.exe` | 20m | 要（`island-win.lock`） | Win 侧钩子/审批/三态/跳回可全测；Mac 侧交 B（等 beta.10 或本地 `build:exe`） |
| B92（#1232） | Win | `claude`、`Git Bash`、`Windows Terminal`（均已装）、本地 `fuyu.exe` | 15m | 要（`island-win.lock`） | 复测剩余第 2 条（B95 后 Git Bash 状态栏）与第 6 条（模拟过期胶囊修复）；本机代理无真实官方 `rate_limits` 用模拟输入 |
| C101.5（#654） | Win + Mac | 本地 `fuyu.exe`、记事本/浏览器（已装） | 25m | 要（`island-win.lock`） | 先跑完 Win 单屏 1–6/8–15/23–31/33/35；Mac 16–22/32/34–36 交 B；Win 副屏（3/34）与触控板捏合（7/20）留硬件残余 |
| C137.5（#1021） | Win + Mac | `claude`、`wt`（已装）、本地 `fuyu.exe` | 25m | 要（`island-win.lock`） | Win 深浅色、三样式、多会话叠放、Y/N/T、滚动、16 项设置全可测；Mac 真刘海第 3–4 条交 B |
| C145（#1087） | Win + Mac | `VS Code`（已装）、本地 `fuyu.exe` | 15m | 要（`island-win.lock`） | Win 侧 1–4/6 条全可测；Mac 侧第 5 条（菜单栏叫回）交 B |
| C209 | Win + Mac | 记事本/浏览器（已装）、本地 `fuyu.exe` | 15m | 要（`island-win.lock`） | Win 单屏测 1/2/4/6 条（按应用贴边/勿扰/无 `.exe`/清空 CPU）；第 3 条双屏单屏测不了，第 5 条交 B |
| C210 | Win / Mac | 本地 `fuyu.exe`（清测试用 `fuyu-first-hints`） | 15m | 要（`island-win.lock`） | 展开收起 5 次触发小贴士、悬停 8 秒、不再显示开关、快捷键/行为页跳转、英文窄岛截断全部可测 |
| D102（#821） | Win | `网易云音乐` / `汽水音乐`（已装）、本地 `fuyu.exe` | 25m | 要（`island-win.lock`） | 10 分钟连续播放 + 10 分钟收起闲置 CPU/线程采样、seek/切歌同步（无多物理声卡则不测耳机热插拔） |
| D104（#835） | Win | `VS Code` / 记事本（已装）、本机回环 mock HTTP、本地 `fuyu.exe` | 20m | 要（`island-win.lock`） | 第 1/3（杀 GPU 子进程自愈）/4（热键清空+免密钥回环）/5 条全可测；仅第 2 条真实系统睡眠唤醒会断 SSH 留用户 |
| D113（#1061） | Win + Mac | `QQ`、`微信`（均已装）、本地 `fuyu.exe` | 15m | 要（`island-win.lock`） | Win 侧第 5–8 条（真岛示例三种方式、通知设置、微信两行子开关、折叠不跳走）全可测；Mac 第 1–4 条交 B |
| D150 | Win + Mac | 本地 `fuyu.exe`、任务管理器 / 进程树采样 | 20m | 要（`island-win.lock`） | 核对运行诊断 WebView2 进程数与内存、关设置对比、关于页摘要入口，并复测 `idle-usage.md` 参考数；Mac 第 3 条交 B |
| E36（#289） | Win + Mac | 本地 `fuyu.exe` | 40m | 要（`island-win.lock`） | 补 Windows 第 3/5 阶段闲置内存与冷启动基准、第 2–6 阶段真岛核对；Mac 1 小时长跑与真岛核对交 B |
| E66.14（#1041） | Win + Mac | `网易云音乐`、`汽水音乐`、`Chrome`（已装）、本地 `fuyu.exe` | 15m | 要（`island-win.lock`） | 先验已装的网易云、汽水、浏览器不弹、前台静音与 3 秒收起；未装的 QQ 音乐/酷狗/Spotify 留注；Mac 侧交 B |

---

## B 类：AI 在 Mac 上能测（12 项）

| 编号 | 平台 | 需要什么 | 预计多久 | 要不要岛锁 | 是否要等 beta.10 / 备注 |
|---|---|---|---|---|---|
| A13（#765） | Mac | `Ghostty` / `tmux`、`Cursor` / `VS Code`、已授辅助功能与自动化权限 | 20m | 要（`island-mac.lock`） | **要等 beta.10**（或用含 `760ba52d2` 的本地 `build:exe`，旧包会改走 agent 钩子） |
| G1.3 | Mac | 本地 `Fuyu.app`、`orca computer`、Mac 已接的外接屏 | 25m | 要（`island-mac.lock`） | **不用等 beta.10**（用本地 `build:exe`）；验 NSPanel、点穿、多屏、全屏、Option 拖动、新手引导 |
| G1.6 | Mac | beta.10 或本地 `Fuyu.app`、`orca computer`、已处理钥匙串弹窗 | 30m | 要（`island-mac.lock`） | **要等 beta.10**（2026-12-05 因钥匙串框与旧包暂缓；验剪贴板/截图/OCR/翻译/文件中转/音量，蓝牙耳机物理拔插除外） |
| G1.7 | Mac | beta.10 或本地 `Fuyu.app`、本机已装 Agent CLI | 20m | 要（`island-mac.lock`） | **要等 beta.10**（强相关全局 agent 钩子，旧包会改走钩子；若弹钥匙串密码框则跳过用量读钥匙串条） |
| G1.8 | Mac | 本地 `Fuyu.app`、`orca computer` | 15m | 要（`island-mac.lock`） | **不用等 beta.10**（本地 `build:exe` 即可）；验插件宿主进程组、`platforms` 提示、快捷键与系统事件 |
| G1.9 | Mac | 本地 `Fuyu.app`、Apple Music 或网页音频、`orca computer` | 15m | 要（`island-mac.lock`） | **不用等 beta.10**（本地 `build:exe` 即可）；验 `mediaremote-adapter`、播放控制、歌词与内建屏亮度 |
| G1.11 | Mac | 本地 `Fuyu.app`、MacBook 内建刘海屏、`orca computer` | 15m | 要（`island-mac.lock`） | **不用等 beta.10**（本地 `build:exe` 即可）；验刘海贴合、两翼短提示、收起缩进与弹窗标题带 |
| G1.29（#615） | Mac | 本地 `Fuyu.app`、内建屏 + 外接屏、`orca computer` | 15m | 要（`island-mac.lock`） | **不用等 beta.10**（已合入 main，本地 `build:exe` 即可）；验吸顶、防拖出屏幕、老设置迁移与外接屏 |
| G1.30（#631） | Mac | 本地 `Fuyu.app`、`TextEdit`、`orca computer` | 10m | 要（`island-mac.lock`） | **不用等 beta.10**（本地包先验启动不抢焦点；正式版开机/更新后重启可随 beta.10 复验） |
| G1.31（#632） | Mac | 本地 `Fuyu.app`、`TextEdit`、`orca computer` | 10m | 要（`island-mac.lock`） | **不用等 beta.10**（本地 `build:exe` 即可）；验悬停样式即显、点击不收、前台打字不抢键盘 |
| G1.32（#693） | Mac | beta.10 或本地 `Fuyu.app`、`orca computer`（先关开发版释放 `⌃⇧1`） | 10m | 要（`island-mac.lock`） | **要等 beta.10**（或本地 `build:exe`，补测 2026-12-05 剩余 3 条：单按 Control、⌃⇧ 拖岛、先按 Control 再截图） |
| G1.33（#725） | Mac | 本地 `Fuyu.app`、内建刘海屏 + 外接屏、`orca computer` | 15m | 要（`island-mac.lock`） | **不用等 beta.10**（本地 `build:exe` 即可）；验自动形态在内建刘海屏与外接屏间拖动切换 |

---

## C 类：必须用户本人（24 项）

| 编号 | 平台 | 需要什么 / 卡在哪 | 预计多久 | 要不要岛锁 | 可拆给 AI 的子项说明 |
|---|---|---|---|---|---|
| A6 | Win | **外部用户日志**：需 #原报告人 更新后在真实 VS Code 环境提供 `agent-focus.log` | 5m（等用户发日志） | 不要 | 无 |
| A19（#968） | Win + Mac | **未装软件 + 账号**：winrel 未装 `WorkBuddy`（国内版/AI）和 `Claude Desktop`（普通/MSIX），装软件需用户批准 | 20m | 要 | 无（装完且登录后可交 AI 测） |
| B47（#179） | Win + Mac | **多款未装软件 + 真实账号**：总清单含 WorkBuddy / Claude Desktop / TRAE / Qoder / CodeBuddy / OpenCode 等未装客户端 | 60m | 要 | 其中已装的 Claude Code / Cursor / VS Code / Antigravity / Copilot 子集可拆给 A/B |
| B60（#607） | Win | **未装软件 + 账号**：winrel 未装 `Claude Desktop`，需登录账号创建父子会话核实路径与挂接 | 15m | 要 | 无 |
| C108（#792） | Win | **未装软件**：winrel 未装飞牛音乐桌面版（`xtMusic`）与无 SMTC 的 `foobar2000` | 15m | 要 | 设置页「添加音乐软件」选运行中进程/手输 `.exe` 可由 AI 在 winrel 5m 先测 |
| C112（#823） | Win + Mac | **真实邮箱授权码 + 代发真实消息**：需配置真实邮箱密码并收发含验证码的真实邮件与 QQ 消息 | 15m | 要 | 邮箱阅读页选区复制若已有离线测试邮件可测，真实收发需用户 |
| C113（#825） | Win + Mac | **真实网盘账号 + 未装网盘 + 密码管理器 + 休眠解锁**：需 OneDrive / iCloud / 坚果云双机实测与睡眠唤醒 | 30m | 要 | 本地目录同步与旧版 v1 JSON 升级已在单测覆盖 |
| C115（#842） | Win + Mac | **真实账号与密码**：需坚果云应用密码与真实 Nextcloud / 群晖 WebDAV 账号双机实测 | 20m | 要 | 本地回环 WebDAV 测试已过 |
| C116（#843） | Win + Mac | **未装软件 + 7 家真实账号 + 代发消息**：winrel 未装 Telegram、Discord、WhatsApp、TIM、飞书、钉钉、企业微信 | 30m | 要 | 无 |
| C129（#915） | Win + Mac | **未装软件 + 真实微信收消息**：winrel 未装酷狗（C127），且 C122/C124 需真实微信/QQ 收发消息 | 25m | 要 | 子项 C133（剪贴板行菜单落面板内、底边吸附、密钥打码）AI 在 winrel 15m 可拆出先测 |
| C135.3（#1276） | Win | **物理双屏 + 锁屏密码 + UAC + 未装 OBS**：AI 已测完单屏实时画面/占用/透明效果，仅剩双屏 100%/150%、锁屏解锁、UAC 与 OBS WGC | 15m | 要 | 已无 AI 可补项 |
| C204.15（#1559） | Win + Mac | **产品决策待拍板**：点岛上剪刀按钮是否先收起面板（第 2 条 Mac 确认 AI 已在 2026-12-07 全测过） | 2m（拍板） | 不要 | 拍板若需改代码则交 AI 改并复测 |
| C204.16（#1560） | Win | **物理双屏硬件**：需两块不同缩放屏的 Windows 电脑，测跨屏截图、插拔显示器与改缩放（winrel 仅单屏） | 15m | 要 | 无 |
| C204.17（#1567） | Win | **未装系统语言包**：winrel 仅装 `zh-cn`，安装 Windows 英语 OCR 语言包需用户批准 | 10m | 要 | 第 2 条「仅中文识别器时的设置行与一次性提示」AI 在 winrel 5m 可先测 |
| C204.19（#1587） | Mac | **产品决策待拍板**：Mac 截图选区出现前按 Esc 是否后端截获取消（AI 已复现 6 次，等定方案 1/2） | 2m（拍板） | 不要 | 选方案 2 后交 AI 实现与回归 |
| C211（#1548） | 通用 | **产品决策待拍板**：独立「AI 服务」设置方案的 7 个问题待用户定 | 5m（拍板） | 不要 | 拍板后拆实现任务交 AI |
| D42（#213） | 通用 | **群主账号权限**：需群主导出新微信群二维码或确定永久入群方式 | 5m | 不要 | 拿到新图后交 AI 替换提交 |
| D114（#1074） | 通用 | **收款/付款/建账号 + 决策**：需申请 SignPath / Open Collective、提供微信/支付宝收款码、定国内外渠道 | 15m（决策+账号） | 不要 | 渠道与二维码定好后页面开发交 AI |
| D116（#1126） | Win | **开发者账号/商店提交 + 管理员导证书**：Partner Center 提交审核，或管理员导入自签证书安装 MSIX 测试包 | 20m | 要（本地装包时） | 商店上架后功能回归可交 AI |
| D151（#1561） | Win + Mac | **未装软件**：winrel 未装真 `Excel` 和 `WPS`（需测 10 万行大选区复制对比） | 20m | 要 | 第 1 条剪贴板冷/热打开耗时与 500 条测试数据内存，如允许用临时数据目录可拆给 AI 先测 |
| D167 | Win | **物理多屏不同 DPI 硬件**：winrel 仅单屏，无法实测多屏不同缩放下嵌入 manifest 的清晰度与位置 | 10m | 要 | 第 2 条单屏系统文件夹/更新对话框 Common-Controls v6 样式 AI 在 winrel 5m 可先验 |
| E94 | 通用 | **产品决策待拍板**：离线装插件方案（Node 导入 + `.fuyu-offline`）的 3 个待定问题 | 5m（拍板） | 不要 | 拍板后交 AI 开发 |
| G1.12 | Mac | **付款（$99/年）+ 实名账号 + 证书私钥密码**：Apple Developer 个人账号注册、签发 Developer ID 证书与 `.p8` 存入 Secrets | 30m | 不要 | 证书入 Secrets 后 G1.13 流水线交 AI |
| G1.20（#383） | Mac | **物理人眼确认 + 钥匙串框**：`NSWindow.sharingType = .none` 在截屏/远程帧中天然不可见，必须用户肉眼看外接 USB-C/DP 屏上剪贴板窗口是否可见 | 5m | 要 | 无（技术上截屏必看不见，只能肉眼） |
