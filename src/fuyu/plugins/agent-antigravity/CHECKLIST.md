# Antigravity（`agent-antigravity`）：行为清单

出处：`docs/architecture/rust-rewrite/features/agents.md`（`agent-antigravity` 与 `agent-approval` 合并节）、`docs/architecture/rust-rewrite/features.md`、`docs/architecture/rust-rewrite/agents-and-messages.md`（「会话列表与状态」「完成/失败/等待的提醒」「钩子安装」「审批与提问」「用量、额度与花费」「远程电脑」）、`docs/architecture/rust-rewrite/data-and-contracts.md`（规则 46）、`docs/architecture/rust-rewrite/features/platform.md`、`docs/architecture/rust-rewrite/checklists/antigravity-approval.md`。

勾上表示新版已实现并有自动化测试通过；缺开发包/契约能力或需真机核实的留空并注明原因。

## 1. 设置、状态与旧版迁移（G1–G13、G85、数据规则 46）

- [x] G1 旧版 `config.json` 缺 `mode` 时认 0.1.0 `enabled`（`true`→`strict`、`false`→`turbo`），都没有取原值；有 `mode` 但值不认识时整份按损坏处理
- [x] G2 `skipReadOnly`、`followCliRules`、`allowCloudAi` 只认布尔值，其他类型沿用默认值；整份非 JSON 对象（含数组、`null`）按损坏处理
- [x] G3 `allowPrefixes` 去首尾空格、连续空白合并为单个空格、保序去重；空行和超过 200 字的行忽略，超过 50 条的后续项忽略，并在界面提示生效条数（修复旧版第 11 节静默丢弃无提示的问题）
- [x] G4 / G5 设置项通过清单 `settings` 声明，主程序绘制并原子持久化；改动经 `settings_changed` 立即同步到钩子、AI 状态与审批策略
- [x] G6 / 数据规则 46 首次启动经 `legacy/v1` 只读导入旧版 `plugins-v3/data/@fuyu/antigravity-approval/config.json`（及 `plugins/data/...` 兜底，损坏时回退 `.bak`）与 `agent-config-dirs.json` 的 `antigravity` 目录覆盖；临时 I/O 读不出时不覆盖、下次启动再试
- [x] G7 / G85 / M16 设置损坏且无有效 `.bak`（或当前 `mode` 值非法）时，不退回 `turbo`，强制按最严档（`strict`、`skipReadOnly = true`、`followCliRules = false`、`allowCloudAi = false`）运行，并在页面醒目提示重新选择档位，直到用户选定合法档位
- [x] G8 「最近的命令」只在内存保留（`#[serde(skip)]`），最多 6 条、每条截断到 200 字，重启清空；`turbo` 档不记录；含「没人处理，已拒绝」/ `No answer, denied` 等全部 7 种结果标签且中英对等
- [x] G9 / M13 / 规则 13 新装默认 `turbo`（不拦命令）：启动时不写 `~/.gemini`；即使用户点「安装钩子」，`turbo` 档也只装非阻塞状态钩子，不装拦 `run_command` 的审批钩子
- [x] G10 / G68 `~/.gemini`（或自定义 `configDir`）不存在时显示未找到 Antigravity，不往磁盘创建目录或写钩子
- [x] G11 / G12 钩子统一装入 `<gemini>/config/plugins/fuyu-next/`（`plugin.json`、`hooks.json`、可选 `rules/AGENTS.md`），不把旧版 Node 路径写进钩子，且切换 `mode` 时自动增删 `PreToolUse` 的 `run_command`（超时 150 秒）

## 2. 钩子安装、接管、回复标记与 CLI 状态栏

- [x] 只在用户点「安装钩子」或「接管」后才写入配置文件；装过的话，停用再启用或文件丢失后启动自动补回（停用再启用时的自动补回没单独测）
- [x] 新钩子使用 `config/plugins/fuyu-next/`，命令走 `fuyu relay`，不含 `fuyu-agent-` 字样，避免被同装的旧版浮屿误判过期改回
- [x] 检测并接管三处旧钩子：旧版主程序的 `config/plugins/fuyu/hooks.json`、更早的 `config/hooks.json` 顶层 `fuyu` 组（保留用户自己的其他组）、以及旧官方插件 `config/plugins/fuyu-antigravity-approval/hooks.json`（淘汰旧 Node 脚本依赖）
- [x] 接管前为被改动的旧文件在同目录留存 `.before-fuyu-next`（多次不同内容顺延 `-2`、`-3`）；页面提示在旧版关闭自动连接/更新并停用旧审批插件，以及手机在未接管前收不到审批
- [x] 全部外部文件写入走 `fs/v1::edit`（`Lasts::UntilOff`）：点「移除钩子」或停用/卸载插件时逐字节还原旧钩子并删掉新建文件与空目录；外部并发修改冲突时自动重试（最多重试 2 次，仍忙则报错不乱写）
- [x] 读不懂（非 UTF-8、坏 JSON）的配置文件原封不动并报错提示
- [x] Antigravity 的 `config/config.json` 中将本插件设为 `enabled: false` 时显示「已在 Antigravity 里关闭」，启动不自动重装
- [x] `replyMarker` 打开时在 `config/plugins/fuyu-next/rules/AGENTS.md` 写入 `<!-- fuyu: reply marker v5 -->` 标记块，关闭或移除钩子时干净撤除且保留用户手写内容；旧版已开标记时可迁入
- [x] `<gemini>/antigravity-cli` 存在时接管 `antigravity-cli/settings.json` 的 `statusLine`（走 `fuyu relay statusline antigravity`），把用户原命令存入 `<fuyu-home>/antigravity-statusline-next.txt` 接续执行，无原命令时置 `stack_with_default: true`；移除或切换 `configDir` 时按各目录原样还回，别人后来改过则不抢
- [x] 浮屿更换安装位置后显示「钩子不全」并支持点「修复钩子」替换为新路径

## 3. 命令筛选：只读判断、放行开头与 agy CLI 规则（G14–G38、G74–G76、G79）

- [x] G14 `fuyu relay` 输入上限（`MAX_BODY = 4 MiB`）与插件超大命令保护（4 MB 命令输入不崩溃、分批/常数空间扫描不超指令上限）
- [x] G16 / G17 解析 `conversationId`（回退 `session_id`）与 `toolCall.name`（剥离 `__` 前缀后只拦 `run_command`）；命令依次取 `args.CommandLine`、`args.command`；目录依次取 `cwd`、`args.Cwd`、`workspacePaths[0]`（剥离 `file:///`）、`asked.cwd`；解析不出或非 `run_command` 或 `turbo` 档立即空回包（`HandBack`）（`session_id`、`args.command`、`cwd` 这几条回退没单独测）
- [x] G18 / G24 / G25 命令按 `;`、`&&`、`||`、`|`、换行拆段（引号内不拆）；含重定向（`2>&1` 及非 Windows 的 `2>/dev/null` 除外）、`$(...)`、反引号、单 `&`、未闭合引号、`(` 子壳、控制字符、行尾悬挂反斜杠时，只读与放行开头两条路都不静默放行
- [x] G26 放行开头按整段相等或后接空格匹配，且允许盖过高危/敏感处检查（用户明确填的开头算数）
- [x] G19 / G27 / G28 `followCliRules` 开启且 `transcriptPath` 含 `.gemini/antigravity-cli/` 时，现读 `antigravity-cli/settings.json`（读不出当无规则，只认 `command(...)`）：`toolPermission == "always-proceed"`、任一段命中 `deny` 或每段都命中 `allow` 时记「没打扰」并交回 CLI 自决
- [x] G29 `#` 开头整段注释算过（含特殊引号/元字符的欺骗性注释拒放）；命令后跟 `#` 时带与不带注释两种读法都必须只读
- [x] G30 / G74 / G75 / G76 按平台多 shell 同时校验：Windows 按 POSIX、PowerShell、cmd 三种读法加 `;` 连接读法全部只读才放过（拦弯引号、长横线、`%VAR%`、引号后紧接文字、单引号内 `&|<>"`、`^` 转义、`sort /o`、通配转选项）；macOS 拦 `\r` 与 `!` 历史展开、放过 `2>/dev/null`；PowerShell 短别名只在 Windows 认
- [x] G31 参数敏感的读写两用程序校验：`find`、`sed`（完整脚本只打印校验）、`sort`、`tree`、`less`/`more`、`rg`、`file`、`printf`、`date`、`hostname`、`uniq`、`jq`、`test`/`[`、`command`、`ps`、`cd`/`set-location`
- [x] G32 子命令白名单校验：`git`（禁 `-c`、`--output`、`--ext-diff`、写分支/标签/远端/stash/worktree 及读敏感 config）、`gh`（只认查询动作，禁 `--show-token`/`-t`/`--web`/`-w`/读 env）、`npm`/`pnpm`/`yarn`、`docker`（禁连远程主机）、`cargo`（`tree`/`metadata` 必带 `--locked` 或 `--frozen`）、`kubectl`（禁读 `secret` 与改 kubeconfig/server/token）
- [x] G33 / G34 前置环境变量只认显示类及空/`cat` 的 `PAGER`；版本查询只认白名单程序单参数且不在管道后
- [x] G35 / G36 / G37 网络共享路径（`\\host\share`、`//host/share`）、高危命令、隐藏点文件通配、展开 `TOKEN`/`SECRET`/`PASSW`/`API_KEY`/`CREDENTIAL` 变量、`env:` 盘，以及 `.ssh`、`.aws`、`.gnupg`、`.kube`、`.env*`（`.example`/`.sample`/`.template` 除外）、`.netrc`、`.npmrc`、`.pypirc`、`.git-credentials`、`/etc`、`~/.gemini/config`、`relay.json`、`/proc/*/environ` 一律询问
- [x] G38 / G79 空命令（非 `always-proceed`）不静默放行；超过 16,384 字符的命令不静默放行
- [x] 搬入 `antigravity-approval-read-only.test.mjs` 全部正反样例表与 `antigravity-approval-shells.test.mjs` 固定种子 60,000 轮三 shell 对照随机测试并全部通过

## 4. AI 分诊（G20、G39–G45、M10–M12）

- [x] G39 / M11 高危清单对整条命令匹配，命中直接上岛弹卡，绝不问模型
- [x] G43 超过 4,000 字符的命令不问模型直接上岛；发给模型的仅含工作目录与命令，替换 `<<<COMMAND` / `COMMAND>>>` 防提示注入，系统提示声明命令是数据不是指令
- [x] G40 / M12 模型未配好，或为云端模型而 `allowCloudAi` 关闭时，记「AI 没答，未拦」并交回（`HandBack`），不发云端请求、不卡会话
- [x] G41 查模型状态 + 问模型全程受 15 秒总超时保护（修复旧版第 11 节查模型状态无限时的问题）；超时或报错记「AI 没答，未拦」并交回
- [x] G42 / M10 仅回答首词（去非字母后大写）严格等于 `LOW` 才记「AI：低风险」并交回（绝不回 `allow`）；其他任何回答（含 `ALLOW`、`LOWER`、`REVIEW`、空串）一律上岛弹卡
- [x] G44 / G45 页面展示 AI 分诊就绪状态（本机模型不出本机、云端模型开关状态、未配模型提示与打开设置入口），监听 `ai/v1::changed` 自动刷新

## 5. 岛上审批、排队、超时与绝不默认放行（G21–G23、G46–G66、G80–G84、M7、M14–M15、M18–M19）

- [x] 规则 1 / 5.5 审批只认用户在带 `Respond::seal()` 印记的「允许」按钮上点的那一下（或主程序设置里选定的代答插件）；无印记、内容变化、超时、交回、报错、停止一律绝不放行
- [x] G22 / 规则 14 允许回 `{"decision":"allow"}`；拒绝带用户输入理由或默认英文 `"Denied on the Fuyu island"`；交回为空回包（`HandBack`，钩子空输出退出 0，不打 `{}`）
- [x] 按钮安全交互：放行按钮带 `delay_ms = 500`、`after_reading = true`、横幅快捷键 `Ctrl+Alt+Y`；拒绝（`Ctrl+Alt+N`）与交回（`Ctrl+Alt+E`）不要求滚到底；切换下一张卡时在 `approval` 与 `approval-next` 两个横幅槽位间轮换使 0.5 秒防误触重新生效
- [x] 岛上横幅被点叉（`Closed::Dismissed`）或勿扰退回（`Closed::HandedBack`）时立即交回并换下一张；插件自己更新/撤回（`Closed::Withdrawn`）不误交回
- [x] G61 / G63 / G64 / G80 同一会话一次只出一张激活卡，同会话后续请求排队且排队中不可提前点决定；不同会话互不阻塞；分诊阶段各问各的模型互不排队
- [x] G65 / G82 / `agent-claude` 截断规则：超长命令照常弹卡，展示开头、结尾与总字符/略去字符说明（或超 400 行提示），且照 `agent-claude` 安全规则对截断内容不提供「允许」按钮（保留拒绝与交回）
- [x] 卡片代码展示：转义隐藏/双向控制字符（`shown`），超过一屏（约 10 行）在卡顶提示总行数，附加参数与工作目录清晰列出
- [x] G83 对方钩子断开（`relay/v1::gone`）时，无论是排队中还是已弹出的卡片都立即移除并收起岛上横幅（修复旧版第 11 节已弹卡片残留 2 分钟的问题）
- [x] G81 / G84 / M18 / M19 无人处理按档限时回话：总时限 138 秒，剩不足 20 秒未轮到弹卡的直接按无人处理拒绝；卡在岛上满 120 秒无人处理时 `strict` 拒绝并附英文原因、`triage` 交回；排到时限未满 120 秒耗尽或插件 `stop` 时 `strict` 与 `triage` 均拒绝并附原因；切到 `turbo` 时全部交回
- [x] `relay/v1` 被其他插件占用（`code::TAKEN`）时页面明确提示，收到请求或重新取得监听后自动清除提示

## 6. 会话列表、注解/转录读取、提醒与窗口跳转

- [x] 解析 Antigravity 状态钩子（`SessionStart`/`start`、`PreInvocation`/`running`、`PreToolUse`/`ask_question`/`ask`、`PostToolUse`/`ask_question`/`answered`、`Stop`/`stop`、`StopFailure`、`SessionEnd`）得出 `Idle` / `Working` / `Waiting` / `Done` / `Failed`
- [x] 提取会话目录（`cwd`、`workspacePaths` 含 `file:///`）、用户提示词（剥离 `<USER_REQUEST>` 外围与 `<ADDITIONAL_METADATA>` 等注入块）、模型名与思考强度（如 `gemini-3.8-flash-high` → `Gemini 3.8 Flash` + `high`）、当前工具摘要（`antigravity_tool_call`）
- [x] 按需分段读取 `.pbtxt` 注解（解析八进制/十六进制转义 `title` 与 `archived: true`；有注解标题时跳过读转录头部；已归档会话与无目录无注解的 `antigravity-cli` 无头运行过滤不列）
- [x] 按需分段读取转录头尾（头部最多 256 KB 识别 `SYSTEM_MESSAGE` 子代理并过滤、提取首句 `<USER_REQUEST>` 标题，缺失 `transcript_full.jsonl` 回退 `transcript.jsonl`；尾部只读末尾 256 KB 提取最后回复、`✓`/`↩`/`⋯` 标记与问句结尾、运行中工具、本轮开始时间 `created_at`、上下文 token 与百分比，遇 `CHECKPOINT` 清空旧上下文统计）
- [x] 结合 `statusline` 通道上报的 `context_window` 快照计算上下文占用百分比
- [x] 回复以 `⋯` 结尾（10 分钟内）的一轮不算做完、不误弹完成提醒；以 `↩` 或问句结尾算「等你」并按 `waitingNotice` 提醒；正常结束按 `doneNotice` 提醒；浮屿关闭期间暂存的旧报告（`arrived_ms == 0`）不补弹提醒（「↩」和问句结尾两种没单独测）
- [x] 收起条区分「Antigravity 等你确认」（有审批卡）、「Antigravity 等你回答」（`ask_question` 或 `↩` 等待）与「Antigravity 工作中 N」（30 分钟内活跃）
- [x] 会话列表虚拟分页（`list` + `rows`），5,000 条记录也不超节点/消息上限；支持清掉已结束会话（「清掉已结束会话」有实现、没单独测）
- [x] 经 `agents.harness/v1` 向「AI 会话」插件同步完整会话列表，响应 `wanted` 重发；有审批卡挂着时交出去的状态始终为 `Waiting` 且不标 `stale`；Orca 中无卡等待满 1 小时标 `stale`
- [x] 点击会话或交回审批卡时经 `terminals/v1::jump` 跳转，并按转录路径识别 `Desktop` / `Ide` / `Cli` 设置优先窗口列表（`Desktop` 优先跳 `antigravity` 桌面端）；未看回合标「没看」，跳转成功、点卡、开新一轮或独占前台窗口时自动消掉并通知 `agents.harness/v1::seen`
- [ ] 额度查询（`agents-and-messages.md`「用量、额度与花费」规则 15–17）：已在 `src/fuyu/plugins/agent-usage/src/antigravity/` 实现，`sdk/contracts/` 无 `agent-usage.source/v1`，本插件不重复造接口
- [ ] 手机 / 桌面端发消息（Mac `control/antigravity_desktop.rs`）：缺能力（`sdk/contracts/agents/` 暂无 `agents.control/v1` 契约）
- [ ] SSH 远程主机钩子与镜像会话（`antigravity_remote.rs`）：缺能力（`sdk/contracts/` 暂无 `ssh-hosts/v1` 与 `agents.home/v1` 契约）
- [ ] `sdk/relay` 原生 `Decision::Deny` 编码：当前 `src/fuyu/sdk/relay/src/agents.rs` 的 `format_of` 尚未列入 `"antigravity"`（`rules.md` 规定禁改 `sdk/relay/`），放行已由插件经 `Reply::Answer({"decision":"allow"})` + `Respond::seal()` 直接输出，拒绝走 `Reply::Deny` 需 `sdk/relay` 合入 `"antigravity"` 格式支持（已在报告写明）

## 7. 界面、双语、无障碍、窄窗口与体积

- [x] `text/zh.toml` 与 `text/en.toml` 键集合完全一致，无漏翻、无残留占位符、英文界面无汉字
- [x] 页面、收起条、审批横幅、提醒横幅、跳转横幅在空状态、加载/连接各状态、错误状态、有卡与多会话状态下均通过中英双语 `Fake::audit` 检查（读屏名字、键盘可达、440px 窄窗口不溢出）和 `< 360px` 超窄视口渲染校验
- [ ] `plugin.wasm` 打包体积 ≤ 600 KB（待合并编译实测填数）（实测 1,028,050 字节，超 600 KB；和别家代理插件一样按大插件 1 MB 登记，离上限还有 20 KB）
- [ ] 真机核实：Windows / macOS 真 Antigravity IDE、桌面版与 `agy` CLI 钩子触发、岛上点「允许 / 拒绝 / 交回」与窗口跳转

## 8. 旧代码修复提交逐条核对

| 提交 | 修的什么 | 怎么处理 |
|---|---|---|
| `3d97e62c1` | 初版 Antigravity 岛上审批官方插件 | 有测试 |
| `75d99466b` | 拆分为 `turbo`（默认不拦、不装钩子）与 `strict` 两档，兼容旧 `enabled` 字段 | 有测试 |
| `64aed6687` | 中文放行开头说明示例文案 | 有测试 |
| `79d167c99` | 新增 `triage` AI 分诊档、高危命令直达岛上、只认 `LOW`、云端模型默认关且不代点允许 | 有测试 |
| `afa829e32` | 钩子放行/交回/出错一律空输出退出 0（不输出 `{}`），卸载停用时清理钩子目录 | 有测试 |
| `a0554ded0` | 增强只读命令解析（全局参数、PowerShell 管道、引号内分隔符、`gh`/`npm`/`pnpm`/`docker`/`cargo`/`kubectl`） | 有测试 |
| `a5f7f9760` | 全新安装无数据目录时原子保存设置，保存失败不改生效配置并显示原因，坏配置用保守值 | 新版没这回事（主程序管理 `settings` 持久化；旧坏配置导入走最严档保护，有测试） |
| `09c8f7fe2` | 会话扫描按文件时间戳缓存钩子输入避免重复读盘 | 新版没这回事（钩子经 `fuyu relay` 直推内存，仅对变动的注解与转录按需读，有测试） |
| `597deb63e` | 目录未变复用扫描结果、有注解标题时不读转录头、追加转录不重读头部 | 有测试（有注解标题时不读转录头，同一转录头部结果缓存不重读） |
| `7507be195` | macOS Antigravity 桌面版 L2 回复适配器 | 已加条目（缺 `agents.control/v1` 契约） |
| `b74c821df` | 失败会话携带结束状态 | 有测试（`StopFailure` 置 `Status::Failed` 并提醒） |
| `084b69a36` | 旧版 v3 宿主新接口导出兜底 | 新版没这回事（v4 统一契约调用与 `not-ready` 错误码） |
| `406e586cb` | 家目录文件权限保持私有 | 新版没这回事（无 `relay.json` 密钥文件，命名管道由主程序验本用户身份） |
| `57bf5b297` | 判断只读前先检查读写两用程序的参数与读密钥路径 | 有测试 |
| `22710a156` | 钩子目录一时删不掉后设置页与后续操作仍可用 | 有测试（`fs/v1` 操作失败记录 `trouble` 并复位 `busy`，重试可恢复） |
| `2b3d77282` | 钩子等待时长（150 秒）大于 AI 分诊（15 秒）加岛上等待（120 秒） | 有测试 |
| `fa7bd8636` | 审批服务恢复可用后自动清除旧报错提示 | 有测试 |
| `236fe4086` | 看不懂的命令一律询问；旧 HTTP 回包验签防重放 | 有测试（只读白名单有测试；HTTP 签名走主程序命名管道加 `Respond::seal` 按钮印记，有测试） |
| `35a519969` `3a07fb56f` | 读不懂或非 UTF-8 的配置文件绝不当空文件覆盖，保留用户已有配置 | 有测试 |
| `c26d568bc` | Windows 钩子不改终端代码页 | 新版没这回事（直接运行 `fuyu.exe relay` 原生二进制，无脚本改 `chcp`） |
| `2a56e8715` | 按每个可能执行的 shell 拆词校验一致只读才放行，密钥文件 0600 | 有测试（含 60,000 轮多 shell 随机对照测试；新版无 `relay.json` 密钥文件） |
| `e44ad9145` | 跟进 PowerShell 与 cmd 语法细节（弯引号、长横线、单引号内元字符、引号紧接文字、`^` 转义、钩子目录敏感保护） | 有测试 |
| `951b0146f` | Windows 下拦截 cmd 隐藏目录变量（`%=C:%`、`%cd%`、`%cmdcmdline%` 等） | 有测试 |
| `f4df1b740` | 带注释和尾逗号的 JSON 配置读写不丢注释、移除逐字节还原 | 有测试 |
| `5ee3d08ac` `092177cb9` | 移除钩子后不留空文件与空目录，只删本插件建的文件 | 有测试 |
| `a72440589` `222b228c0` | 移除或切换配置目录时保留用户配置并按目录各还各的 `statusLine` 原命令 | 有测试 |
| `0f543b63e` | 配置文件暂时读不出时不覆盖用户选的档和放行开头 | 有测试 |
| `62ec469e3` | 设置损坏且无备份时启用最严档并提示重选，不悄悄退回 `turbo` | 有测试 |
| `8101df258` | 最严档下只读命令照样不打扰；放行开头合并清理不丢项 | 有测试 |
| `3ff053a1f` | 大量命令同时要审批时排队逐一询问，超长命令截头尾附总长（判断用全文） | 有测试 |
| `6398d910c` | 无人处理或插件停下时按所选档回话，对方放弃的请求及时出队 | 有测试 |
| `771c79edc` | 钩子和状态栏不依赖外部可变脚本目录 | 新版没这回事（无脚本目录，统一走主程序 `fuyu relay`） |
| `73d90c7b4` `b2ed0c930` | 钩子命令里的程序写完整路径 | 有测试 |
| `a556510de` | 默认不装拦命令的钩子，不打断连续自动执行 | 有测试 |
| `e83fda0b9` | 卡片标明 Antigravity 来源 | 有测试 |
| `ecbcdefa9` `f801e5154` `f864085fd` | Antigravity 额度桶解析、daemon 发现与分组标名 | 新版没这回事（已归入 `plugins/agent-usage/src/antigravity/` 并有测试） |
