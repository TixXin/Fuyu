# 本机接口：行为清单

出处 `docs/architecture/rust-rewrite/capture-ai-media.md`「十四、本地接口」、`data-and-contracts.md`「4.3 / 5 / 11 / 12 / 15 / 17」、`agents-and-messages.md`、`productivity.md`、`shell.md`，方案见 `features/platform.md`「本机接口」。勾上表示新版已做到并有测试；缺主程序或 SDK 契约的条目留空并写明原因。

## 监听、鉴权与配置文件

- [x] 只听 `127.0.0.1`，首选端口 `39271`，被占时自动换空闲端口并写回 `local-api.json`
- [x] `local-api.json` 字段 `{ enabled, allowWrite, allowNotify, allowActivities, port, token }`，只写自己数据目录里那一份（正式身份下就是旧版那份）；认不出自己的数据目录时不启动、什么都不写（`an_unrecognized_data_folder_starts_nothing_and_writes_nothing`）
- [x] 令牌为 64 位十六进制随机数；没有令牌一律拒绝（401）；`Authorization: Bearer <令牌>` 固定时间比较；复制令牌走 `clipboard/v1` 的 `unrecorded: true` 不进剪贴板历史
- [x] 重新生成令牌时先写盘成功再生效，写盘失败保留旧令牌继续可用；主程序发的令牌没换成或旧挂载卸不掉时报失败（`a_gateway_token_that_does_not_change_is_reported_as_a_failure`）
- [ ] 跨主程序重启保持原令牌不变：插件已保存原令牌，但主程序 `http-server/v1` 的 `Mount` 目前没有 `token` 入参，每次主程序冷启动挂载路径时会生成新会话令牌
- [x] 带 `Origin` 头的请求一律回 `403`；`Host` 只认 `127.0.0.1:<port>` 与 `localhost:<port>`，其余回 `403`（插件与主程序网关双重校验；主程序网关拦截时返回纯状态码而非 JSON 体）
- [x] 请求体上限 64 KB，超过或落成大块 `Blob` 回 `413`；非 JSON 对象回 `400`；路径对但方法错回 `405`；未知路径回 `404`；返回 `{ ok: true, data }` 或 `{ ok: false, error }`
- [x] 查询参数里的 `+` 当空格，真加号写 `%2B`
- [x] 插件闲置停掉时端口和挂载留着（主程序代管，来请求再把插件叫起来）；实时活动和外部 Agent 状态只留在内存里（`in_memory`），叫起来接着用；还在等回答的提问由主程序攥着请求，叫起来时重新摆出来；同一个请求只处理一次
- [x] 插件停用时端口、挂载、横幅由主程序收回（`http-server/v1` 放掉这个插件的全部）
- [ ] 停用时把 `local-api.json` 的 `enabled` 写成 `false`：插件分不出「闲置停掉」和「被停用」，文件里留着 `true`，命令行会连不上

## 开关与各功能路由

- [x] `GET /v1/health`：只要令牌有效即回 `{ app: "Fuyu", version, apiVersion: 1, allowWrite, allowNotify, allowActivities }`
- [x] 对应功能插件未启用时回 `503` 并写明谁关着：待办看 `@fuyu/todos`，每日笔记看 `@fuyu/notes`，Agent 状态、提问与改剪贴板确认看 `@fuyu/agents`，剪贴板看 `@fuyu/clipboard-history`，弹消息和实时活动看 `@fuyu/messages`
- [x] 待办路由：`GET /v1/todos`（`date`、`source`、`externalId`）、`GET /v1/todos/days`（`from`、`to`）、`GET /v1/todos/{id}`、`POST /v1/todos`、`PATCH /v1/todos/{id}`、`DELETE /v1/todos/{id}`；写操作需 `allowWrite`（否则 `403`），非法待办 id 回 `404`
- [x] 每日笔记路由：`GET /v1/note`（`date`）、`PUT /v1/note`（`note` 或 `append`，需 `allowWrite`）
- [x] 剪贴板读取：`GET /v1/clipboard`（`limit` 默认 20、最多 50，每条最多 4000 字，敏感条目保持遮罩，大列表经 `TurnPace` 分批读取）；需 `allowClipboardRead`（否则 `403`），剪贴板历史记录本身关闭时回 `409`
- [ ] 剪贴板读取开关与 `@fuyu/clipboard-history` 联动：`clipboard-history/v1` 契约暂未暴露 `localApiRead` 字段，暂由本插件自己的 `allowClipboardRead`（默认关）把关
- [x] 剪贴板修改：`POST /v1/clipboard/{id}`（`copy` / `pin` / `unpin` / `delete`），不看 `allowWrite`，每次在岛上按当前语言询问用户，最多等 120 秒；允许后才执行，拒绝回 `denied`，超时或关闭回 `unanswered` 绝不替用户放行
- [x] 外部 Agent 状态：`PUT` / `DELETE /v1/agent-status/{source}`，需 `allowWrite`；最多 16 个来源（第 17 个回 `429`），校验 `source`、`phase`、`name`、`title`、`taskId`、`host`、`cwd`、`agent` 名单，经 `agents.harness/v1` 同步会话并响应 `wanted`
- [x] 弹消息：`POST /v1/notify`，需 `allowNotify`；校验未知字段回 `400`，`durationMs` 1000–30000 默认 5000，每来源每分钟最多 10 条、同时最多 16 个活跃来源（超限回 `429`，安静满 1 分钟的来源让位）；静音来源回 `200` 且 `shown: false`
- [ ] 弹消息走公共 `notices/v1` 并感知主程序免打扰：`sdk/contracts/` 暂无 `notices/v1` 与免打扰查询契约，现直接投递到本插件声明的 `island.banner/v2`
- [x] 实时活动：`GET /v1/activities`、`PUT` / `DELETE /v1/activities/{id}`、`GET /v1/activities/{id}/wait`（`timeout` 默认 60 秒、最长 300 秒）；需 `allowActivities`，关掉开关立即清空岛上活动并唤醒等待；最多 16 项、每来源每分钟最多 300 次更新、最多 3 个按钮、未知字段回 `400`、换来源回 `409`
- [x] 活动等待与按钮队列：沙箱无阻塞记编号，最多 32 个并发等待（超限回 `429`）；多个等待时点击只给最后来的，被顶替的只等结束或超时；没人等时点击排队最多留 8 次；完成后留 10 秒、1 小时无更新自动过期；收起条显示进度条，带按钮或 `waiting` 弹横幅
- [ ] 实时活动走公共 `activities/v1` 与其他插件共享列表：`sdk/contracts/` 暂无 `activities/v1`，本机接口活动现由本插件自己维护并展示在收起条、横幅与插件页
- [x] 提问：`POST /v1/ask`，校验未知字段回 `400`，选项 2–4 个或默认 `yes`/`no`，支持 `allowText`（回答最多 2000 字）与调用方「总是允许 / 拒绝提问」，最多排 8 个（超限回 `429`），默认 300 秒、最长 600 秒；超时、点叉或客户端断开（`gone`）回 `unanswered`，绝不替用户选
- [ ] 提问与改剪贴板走公共 `approvals/v1` 及岛窗口关闭即刻回 `503`：`sdk/contracts/` 暂无 `approvals/v1` 且 `island/v1` 暂不报告岛窗口开关状态，现由本插件自己的 `island.banner/v2` 与页面承载卡片
- [x] 插件重启接回在途请求：`start` 时调 `http-server/v1` 的 `pending(())` 分批接回挂起请求

## MCP 工具与三家客户端一键配置

- [x] 插件工具目录与路由：`GET /v1/mcp/tools`、`POST /v1/mcp/tools/call`、`POST /v1/mcp/tools/cancel`；名字 `<插件>__<工具>` 最长 64 字，非官方插件加 `-<12 位 sha256>`，重名冲突剔除；官方默认开、第三方默认关，`toolsOff` 优先；说明加来源前缀，仅官方插件透传 `readOnlyHint`；Schema 最多 32 层、6000 字，拦截隐藏控制字符与双向覆盖符；`callId` 校验
- [ ] 跨插件收集与调用 `ai.tools/v1` 及对外提供 `local-api/v1`：`sdk/contracts/` 暂无 `ai.tools/v1` 与 `local-api/v1` 契约，路由与清洗目录已就绪，待契约落地后接入
- [ ] `fuyu mcp` / `fuyu health` / `fuyu activity` 命令行子命令：归 `sdk/cli`（不在 `plugins/local-api/` 目录范围内）
- [x] 一键写三家 MCP 配置：Claude Code（`~/.claude.json`）、Codex（`~/.codex/config.toml`，`tool_timeout_sec = 630`）、Cursor（`~/.cursor/mcp.json`）；经 `relay/v1` 的 `program(())` 检测 `fuyu` 命令路径，只改 `fuyu` 条目，保留注释、表与换行符，读不懂或损坏的配置绝不覆盖，改前写 `.fuyu-backup`，走 `fs/v1` 的 `edit`（`Lasts::UntilOff`）并在点移除或停用插件时自动还原

## 旧数据迁移与界面

- [x] 首次启动经 `legacy/v1` 只读导入旧版 `local-api.json`（端口、开关）及旧版静音来源、提问调用方与工具开关，不改旧文件；未读全时下次启动再试
- [x] 中英两份文案键完全一致（有测试）
- [x] 岛上页与设置管理页支持中英文、窄窗口自适应、加载态、空状态、错误状态（监听失败、令牌保存失败、MCP 配置损坏、关联功能未启用跳转设置）及 Windows PowerShell / macOS `curl` 示例，全部通过 `fake.audit`

## 旧代码的修复提交

- [x] `7e9933f7d` 参数含隐藏或控制字符会被改写的工具直接拒收
- [x] `657cded09` 插件工具名隔离、64 字上限、非官方 12 位哈希、单工具损坏不影响其他工具
- [x] `289092ba2` 无人新等时的第二次按钮点击保留给下一次等待（最多 8 次）
- [x] `134b26991` 同一活动多个等待时按钮点击只给最后来的等待者
- [ ] `f6ad56965` 无法向用户询问剪贴板修改时立即回 `503`（`@fuyu/agents` 关闭时已回 `503` 并有测试；岛窗口整体关闭状态待 `island/v1` 暴露后补齐）
- [x] `68bb4e1fb` macOS 剪贴板单线程互斥：新版没这回事（剪贴板读写统一归主程序 `clipboard/v1`）
- [x] `8765733e5` 配置测试只走虚拟文件系统，不碰真实环境变量目录
- [x] `5ee3d08ac` 移除 MCP 配置后不留空文件或空目录（由 `fs/v1` 的 `edit` / `undo` 保证）
- [x] `52099de1e` Codex 配置装上再移除后逐字节还原
- [x] `f4df1b740` 带注释的 JSON 配置文件照常写入 MCP 条目并保留注释
- [x] `d8aa2b135` 查询参数里的 `+` 解码为空格，`%2B` 解码为加号
- [x] `4811117a0` TOML 标记块边界识别准确，不吞相邻块
- [x] `3a07fb56f` 读不出或损坏的外部配置文件绝不覆盖，保留用户原有的其他条目
- [x] `740527a47` Codex 配置块更新时保留用户自己的其他表
- [x] `83dd7d612` 令牌换新时旧路径副本写入失败要提示：新版不再写副本，没这回事
- [x] `3b1ac808a` 新令牌先落盘再生效，写盘失败继续用旧令牌；令牌完好时不无故重生成
- [x] `20af86e13` 数据目录与令牌文件仅当前用户可读：新版没这回事（文件权限统一归主程序 `fs/v1` 与家目录模块）
- [x] `26aed7b1a`、`e4abca6ae` 其他插件的活动跟「消息」开关走，不依赖本机接口开关；本机接口自己的活动仍看「消息」开关
- [x] `0d2547732` 审批在无岛时交回：审批端点已拆归 `relay` 与各家代理审批插件，新版没这回事
- [x] `8fcd7e158`、`42d1dbaa6` 旧版网页设置页脚注折叠：新版没这回事（设置表单与界面树由主程序统一渲染）
- [x] `8e7f8d583` `fuyu` 命令行静态链接 VC 运行库：归 `sdk/cli` 与打包构建，新版插件侧没这回事
- [x] `e82bda287` 追加每日笔记不留多余空行：归 `@fuyu/notes` 的 `notes/v1`（`FakeNotes` 与契约已保证）
- [x] `d7d0da8d8` 命令行剩余等待秒数向上取整：归 `sdk/cli`，新版插件侧没这回事
- [x] `b198df05f` 活动按钮文字不溢出、插件名随界面语言：按钮排版归主程序渲染器，本插件文案随 `cx.locale()` 中英切换
- [x] `05bbcbd99` 收起条上的活动带进度（`Trail.progress`）
- [x] `6da27e544`、`ae4d2f93b`、`df7d12320` 外部 JSON / TOML 配置没有浮屿条目时移除操作不碰原文件，保留原有注释与换行
