# 推送到手机：行为清单

出处 `docs/architecture/rust-rewrite/agents-and-messages.md`「AI 代理：手机推送」里的 Bark 与聊天部分、`docs/architecture/rust-rewrite/data-and-contracts.md` 的 `fuyu-agent-push` 和凭据条目，以及 `docs/architecture/rust-rewrite/features/agents.md`。手机 App 锁屏提醒（规则 10–17、19–21）归 `mobile-bridge`，不在此清单。

## Bark 发送与密钥安全

- [x] Bark 服务器地址：留空默认 `https://api.day.app/push`，支持自建 `http://` / `https://` 地址，去掉首尾空白与末尾斜杠；非法地址报 `bark.server`，非 http(s) 协议报 `bark.scheme`（有测试：`tests/bark.rs`）
- [x] Bark 设备 Key 校验与提取：支持裸 Key 或从 Bark 推送网址中提取第一段路径；仅限 1–128 位 `[A-Za-z0-9_-]`，非法报 `bark.key`（有测试：`tests/bark.rs`）
- [x] Bark 设备 Key 只存 `secrets/v1`（条目名 `device-key`），绝不进状态、日志、报错文本和界面回显；查询是否已存只列名字不读值（规则 3，有测试：`tests/bark.rs`）
- [x] Bark 请求：`POST {server}/push`，JSON 含 `device_key`、`title`、`body`、`group: "Fuyu"`，每段最多 300 字；10 秒超时，走 `net/v1` 系统/应用代理；错误码区分 `bark.noKey`、`bark.unreachable`、`bark.unknownKey`（400 且消息含 `device`）、`bark.status`、`bark.keyStore`（有测试：`tests/bark.rs`）
- [x] Bark 只写要点：标题为打码后的会话标题（无标题按工作目录提取项目名，兼容 `*-lanes/<N>`、`*-lane-<N>`、`.claude/worktrees/<名>`，再退回代理显示名，绝不回退 `last_prompt` 对话原文），正文只说发生了什么，不带对话内容、命令或代码（有测试：`tests/format.rs`、`tests/plugin.rs`）
- [x] Bark 发送失败不重试（会话推送只记日志，测试按钮直接显示错误）（有测试：`tests/bark.rs`）

## 排队、离开判断与会话跟踪

- [x] 启动时首份会话快照只作基线，且在空快照之后晚到的启动前已有旧会话也不误推（有测试：`tests/plugin.rs`）
- [x] 仅对 `Session::listed`（未隐藏、未归档）的等你、完成、失败排队，开始干活（Working/Idle）从不推；受事件开关与静音主机名单过滤（有测试：`tests/plugin.rs`、`tests/format.rs`）
- [x] 同一会话新事件替换旧的；对 `AgentsV1::sessions()` 真实降序快照仍严格按更新时间发最新 3 条，更早的丢掉（有测试：`tests/plugin.rs`）
- [x] 人在电脑前不发、先留着，离开后只发一次（规则 1）；`awayMinutes == 0` 时不看人在不在直接推（有测试：`tests/plugin.rs`）
- [x] 等待离开期间，会话被看过（`!unseen`）、归档/隐藏（`!listed`）、消失或状态推进，则丢掉不再推（规则 2，有测试：`tests/plugin.rs`）
- [x] 关掉推送时清空排队（有测试：`tests/plugin.rs`）
- [x] 每次判断是否锁屏现问 `power/v1::is_locked`，不靠缓存标记，且查询在途期间收到 `lock` 事件会立即补查（规则 18，有测试：`tests/plugin.rs`）
- [x] 后台订阅 `agents/v1` 与 `power/v1`，不依赖岛窗口展开、收起或贴边（规则 9，有测试：`tests/plugin.rs`）
- [x] 5,000 条会话批量、4 MB 文本/响应与超大旧配置导入按上限裁剪或经 `timer/v1` 分批让步并申请 `start_afresh`，单条消息不超计算量（有测试：`tests/bark.rs`、`tests/format.rs`、`tests/plugin.rs`）

## 聊天通道（cc-connect）逻辑与规则

- [x] 聊天消息标题与正文发送前打码密钥、令牌、URL 凭据与邮箱（含跨越 16 KB 截断边界的凭据），且标题只打码一次，接管命令保持原样（规则 4，有测试：`tests/format.rs`）
- [x] 开了「只推标题」后聊天正文为空，绝不泄露任何会话内容（规则 5，有测试：`tests/format.rs`）
- [x] 每台电脑的会话路由到自己的机器人，仅同种代理（Claude Code / Codex）且有工作目录时附 `/cd` 与 `/switch` 接管命令（规则 6，有测试：`tests/format.rs`）
- [x] 未配置推送或勾选「借本机」的远程电脑借本机聊天发送，不附接管命令（规则 7，有测试：`tests/format.rs`）
- [x] Discord 正文上限 3500 字、其余平台 600 字，截断加 `…` 并闭合未闭合的代码块；Discord 接管命令行内反引号、其余平台 bash 代码块（有测试：`tests/format.rs`）
- [x] `entrypoint == "sdk-cli"` 判定跳过聊天回推（规则 8，有测试：`tests/format.rs`）

## 旧版迁移与界面

- [x] 从 `legacy/v1` 导入 `fuyu-agent-push`（含坏值与超限回退、旧单项目 `{ project, chats }` 迁为本机、每台最多 20 聊天、最多 20 主机、静音主机去重上限 20）并在插件侧一次性调 `adopt_secrets` 接管 `device-key`；旧配置不完整时下次启动重试（有测试：`tests/plugin.rs`、`tests/format.rs`；主程序 `app/migrate` 登记见下节）
- [x] 清单设置项通过 `show_if` 在总开关关着时收起全部子项、按通道只显示 `server` 或 `titleOnly`；界面中英文双语完整且全部通过 `fake.audit` 共用检查；覆盖空状态、出错状态、窄窗口与标准窗口；同时提供 `settings.page/v2`、`onboarding.step/v1` 与 `island.banner/v2`（有测试：`tests/plugin.rs`）

## 缺能力项（等待 SDK / 主程序 / 其他插件）

- [ ] 主程序 `app/migrate/src/legacy.rs` 的 `ADOPTABLE` 表登记 `@fuyu/push`（旧服务名 `bark`，条目 `device-key`）：插件侧 `adopt_secrets` 已接好，待主程序 `app/migrate` 补一行映射后真机即可搬迁旧 Bark Key
- [ ] 键鼠空闲时长检测：`power/v1` 尚未提供用户空闲秒数 / 离开与回来事件（现仅靠 `is_locked` 判锁屏；`awayMinutes > 0` 且未锁屏时暂视为在电脑前，不误推；`config::is_away` 纯函数已实现并测过）
- [ ] 对外提供 `push/v1` 通用推送契约（供 `agent-notices`、计时、额度、官网重置等调用）：`sdk/contracts/messages/` 尚未定义 `push/v1`
- [ ] 对外提供 `push.channel/v1` 聊天渠道契约并对接 `cc-connect` 插件实际发送与检测插件开关：`sdk/contracts/messages/` 尚未定义 `push.channel/v1`，`cc-connect` 插件尚未迁入新版
- [ ] 按远程主机名静音 `agents/v1` 会话：`fuyu-contracts-agents::Session` 仅有 `remote: bool`，尚无远程主机名字段（本机 `""` 静音与 `PushConfig::is_host_muted` / `route` 已实现并有测试）
- [ ] 暂停提醒（`notice-pause`）联动清队列与压制会话推送：主程序尚未提供提醒暂停状态契约
- [ ] 额度偏低、额度重置、官网重置与 `pushImmediately` 立即推送：需等 `push/v1` 与 `agent-usage` 接入
- [ ] 聊天渠道读取会话 `entrypoint` 与 `AskUserQuestion`/`ExitPlanMode` 等待详情：需等 `agents.transcript/v1` 与 `push/v1` 接入
- [ ] `settings.page/v2` 与 `onboarding.step/v1` 在真机外壳显示：主程序尚未绘制这两种接入点

## 旧代码的修复提交

| 提交 | 作者 | 修的什么 | 怎么处理 |
|---|---|---|---|
| `92fc104a5` | tixxin | Bark 设备 Key 只存系统凭据、界面不回显 | 有测试 |
| `c1c15e7c6` | Louis | 离开再推、只发一次、看过/推进丢掉、`sdk-cli` 不回推（照行为重写） | 有测试 |
| `98ff4651d` `8668140b9` | tixxin | Bark 错误码与多语言文案 | 有测试 |
| `f0aac98b5` `a7cda82b2` | Louis | 按主机路由 cc-connect、多项目多聊天（照行为重写） | 有测试 |
| `456bb2155` | tixxin | 未配置的远程电脑借本机聊天推、不附接管命令 | 有测试 |
| `2dcb697e1` `c2dd260f0` | Tixxin | 每次现问系统锁屏与空闲时间，不靠缓存标记 | 锁屏有测试；空闲计时已加缺能力条目 |
| `39a7751d1` | Tixxin | 统一网络代理 | 有测试（`net/v1` `ProxyChoice::User`） |
| `07cec2aad` | tixxin | macOS 凭据不阻塞主线程 | 新版没这回事（`secrets/v1` 异步） |
| `4b79090f4` | Tixxin | 后台决定推送，岛关着也能推 | 有测试 |
| `5312c6b9a` `b74e2b4d7` `14fa327d0` | Tixxin | 推送密钥与口令打码、标题只打码一次、接管命令原样、只推标题模式 | 有测试 |
| `65a7b3603` `f56cc6ed9` | tixxin | 改名 Fuyu / `com.tixxin.fuyu`（Bark 分组 `Fuyu`） | 有测试 |
| `8fcd7e158` | Tixxin | 设置页长脚注与说明折叠 | 新版没这回事（设置表单归主程序） |
| `3e644e758` | tixxin | 升级回退设置保护 | 新版没这回事（设置归主程序） |
| `c539da25c` | tixxin | 开发版独立凭据服务名 | 新版没这回事（`secrets/v1` 按环境隔离） |
| `7af1e6a69` `85424d4a4` `961802c67` `fa87d7187` `b3c2a9cc9` `20fa01a24` | Tixxin | 模块搬迁与改名 | 新版没这回事 |

## 大小

`fuyu plugin build src/fuyu/plugins/push`：待本次返修重编后更新实测字节数（目标 600 KB 内）。
