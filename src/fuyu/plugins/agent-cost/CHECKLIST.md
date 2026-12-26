# 花费和 Token 历史：行为清单

出处 `docs/architecture/rust-rewrite/agents-and-messages.md`「用量、额度与花费」、`docs/architecture/rust-rewrite/data-and-contracts.md` 4.3 与 `docs/architecture/rust-rewrite/features/agents.md`「agent-cost」。勾上表示新版已做到并有用假服务与造的会话记录写的测试；未读任何真实用户目录，也未在真机岛面上目视核对。

## 必须保住的规则

- [x] 统计窗口内归档的未压缩 Codex 会话（`archived_sessions/*.jsonl`）算进花费与 Token 历史（规则 20，有测试）
- [ ] 归档的压缩 Codex 会话（`archived_sessions/*.jsonl.zst`）解压计入（规则 20：缺 `archive/v1` 解压 `.zst` 或 `scan/v1` 读压缩日志的能力；遇到 `.zst` 时安全跳过且不影响其他日志，会话去重名照认 `.jsonl.zst`，页上写明这部分没算进去，有测试；能解压后去掉那句话）
- [x] 单行超过 32 MiB 的日志只跳过那一行、不占大块内存，后面的行照算；末尾还没换行的超长半行留到下次写完再跳过（规则 21，有测试）
- [x] 同一 Codex 会话同时出现在 `sessions` 和 `archived_sessions`（含改名但带同一 UUID 的归档）只算一次（规则 21，有测试）
- [x] 同一条 Claude 请求（`message.id:requestId`）在同一文件或跨文件重复出现只算一次（有测试）
- [x] 把 Claude Code 和 Codex 来源全部关掉后，页面说明到插件设置里重新打开（规则 23，有测试）

## 花费估算与拆分

- [x] 按公开单价估算 Claude Code 与 Codex 本地日志花费（美元）：输入、输出、5 分钟缓存写入、1 小时缓存写入、缓存读取分开计价，`speed: "fast"` 乘快速倍率，日志自带 `costUSD` 时直接采用（有测试）
- [x] Codex `token_count`：优先取 `last_token_usage`，缺省取 `total_token_usage` 差值；连续相同的 `total_token_usage` 去重；`cached_input_tokens` 与 `cache_write_input_tokens` 从 `input_tokens` 中拆出不重复计；模型从 `turn_context` / `info.model` 继承，缺省回退 `gpt-5`（有测试）
- [x] 三个统计窗口：当前 5 小时块（整点起算，连续活动不超过 5 小时）、今天（本地零点起）、本周（本地周一零点起）（有测试）
- [x] 模型名匹配：精确名、去 `provider/` 前缀、去 `[...]` 后缀、去 `-YYYYMMDD` 日期后缀、最长前缀（`-` / `.` / `@` 分隔）回退；没单价的模型列出名字、不算钱，`<` 开头的合成占位名不列（有测试）
- [x] 花费拆分：总览（Claude Code / Codex）、按项目、按模型三种维度，今日 / 本周两档周期，按金额降序，超过 8 项折入「其余 N 项」，显示占比（`<1%` 单独标出），表格支持排序与调列宽（有测试）
- [x] 项目路径归一：合并正反斜杠、末尾斜杠、Windows 盘符大小写、`/.claude/worktrees/<名>`、`-lane-<数字>`、`-lanes/<数字>`；无工作目录归为「无项目」（有测试）
- [x] 单价表：内置公开单价表；联网时每 24 小时从 LiteLLM 更新一次（只留 `claude-*`、`gpt-*`、`codex-*`、`o<数字>*` 无斜杠条目，单次下载上限 32 MiB，经 `pieces::fields` 与 `timer::Pace` 分段解析），失败 1 小时后再试；断网或失败时保留已下载价格表，没有就用内置价格表（有测试）

## 预算提醒

- [x] 每日预算、每周预算（0 为关，上限 100,000 美元）：Claude + Codex 合计达到或超过预算时在岛上发横幅提醒一次，不推手机（有测试）
- [x] 同一天 / 同一周、同一预算值在一次运行里不重复提醒；跨天 / 跨周或改预算值后重新提醒；已提醒集合只放内存：插件闲置停掉再起来不重复，浮屿退出重开后仍超预算会再提醒一次（有测试）
- [x] 横幅因勿扰或不可见被主程序交回（`Closed::HandedBack`）时撤回本次已提醒记号，下次可显示时补提醒（有测试）

## Token 历史与热力图

- [x] 按本地日期分桶保存最近 400 天 Claude Code 与 Codex 的 `input`、`output`、`cacheWrite`、`cacheRead`，跨本地零点切分，时区变化（`TimerV1::clock`）后按新时区计算边界（有测试）
- [x] 合并索引与断点续读：花费账本与 Token 历史合成一份 `db/v1` 持久化索引，保存文件偏移、修改时间、解析游标、分日小计与近期花费条目；未变文件零读取，增长文件只从上次偏移按 256 KiB 分块续读，文件截短从头重读，重启后接着读（有测试）
- [x] 删日志不丢过去：已跟踪日志被删时，今天之前的分日小计冻入 `frozen` 保留，当天的贡献移除（有测试）
- [x] 容量上限：最多跟踪 2,000 个文件（超出部分最旧的冻入 `frozen`），清理 400 天前的记录，历史数据上限 2 MiB，先落库再清 `scanning` 标记（有测试）
- [x] 扫描节流与分批：自动重扫至少间隔 10 分钟，手动刷新按钮与 `refresh` 命令立即扫描（扫描中不重入）；每批 24 个文件，大文件与大 JSON 用 `timer::Pace` 分回合让出，单条消息不超计算量（有测试）
- [x] Token 概览（1 天 / 1 周 / 1 月 / 1 年 K/M/B 汇总）、按来源占比（1D / 1W / 1M / 1Y 切换，两家百分比相加恒为 100%）、最多 53 周活动热力图（`ChartKind::Heat`）及点选某天查看输入 / 输出 / 缓存和来源明细（有测试）
- [x] 热力图月份标签与窄窗口适配：年初靠近左边缘时首列短尾月份让位给 1 月；窄窗口按宽度在 14–53 周之间收缩周数（有测试）

## 旧版数据迁移与异常状态

- [x] 首次启动经 `legacy/v1` 搬入 `fuyu-settings` 的 `agentCostBudgetDaily`、`agentCostBudgetWeekly`，旧家目录 `agent-config-dirs.json` 的 `claudeCode` / `codex` 自定义目录，`agent-token-history.json`（认 BOM、过滤坏日期、仍在磁盘上的日志不重复计入 `frozen`）与 `agent-prices.json`；旧文件只读不改；`complete: false` 时留待下次启动再试；搬完落库后调 `cx.start_afresh(true)`（有测试）
- [x] 数据库损坏由 `db/v1` 挪开重建并在页上提示；读取出错保留上次结果并给出错说明与重试；写库失败按 `retry_after` 指数退避重试；中英文案键一致（有测试）

## 缺契约或主程序能力、暂未做的条目

- [ ] 对外提供 `agent-cost/v1` 服务：`sdk/contracts/` 中尚未定义 `agent-cost/v1` 契约，按规矩不自造假接口冒充
- [ ] 由各家代理插件经 `agents.harness/v1` 声明抽字段规则、由主程序 `scan.lines` / `scan.json` 全文断点抽字段：`agents.harness/v1` 目前只传会话列表，`scan/v1::lines` 目前只扫文件开头 4 MiB 且无续读与 `.zst` 解压，现由插件经 `scan/v1::tree` 列文件并用 `fs/v1::read` 分块续读
- [ ] 中转站余额（OpenRouter、New API、Sub2API）：`docs/architecture/rust-rewrite/features/agents.md` 已划归 `agent-usage`
- [ ] 真机岛面视觉核对：53 周热力格圆角与配色、窄窗口下表格与指标排布

## 旧代码的修复提交

| 提交 | 修的什么 | 怎么处理 |
|---|---|---|
| `1b6c50048` | 普通 `.jsonl` 单行超过 32 MiB 跳过且不占大块内存、未写完的超长尾行留待下次、Codex 归档按文件名 UUID 去重 | 有测试 |
| `ecd8976d8` | 统计窗口内的 Codex 归档会话计入花费 | 未压缩归档与去重有测试；`.jsonl.zst` 解压缺系统能力，已加条目 |
| `03de9eb1c` | 先落盘再清 `scanning`、冻结日字节上限兜底、紧凑 Token 数字 `1e-9` 舍入、clippy 零警告 | 有测试 |
| `36ecfa774` | 热力图年初靠近左边缘时首列 12 月短尾让位给 1 月标签 | 有测试 |
| `bf9264955` | 热力图小尺寸下格子圆角按比例缩放不变成圆点 | 新版没这回事（热力格绘制归主程序 `ChartKind::Heat` 组件） |
| `c9273fc19` | 岛贴边或勿扰时预算提醒延后，不吞掉当天提醒 | 横幅展示仲裁归主程序；`Closed::HandedBack` 撤回已提醒记号有测试 |
| `c58dac344` | 遍历会话目录直接用目录项元数据 | 新版没这回事（遍历目录归主程序 `scan/v1::tree`） |
| `8fcd7e158` `44f001381` | 设置页长脚注折叠与分组滚动 | 新版没这回事（插件设置页归主程序渲染） |
