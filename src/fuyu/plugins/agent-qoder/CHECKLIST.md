# Qoder、CodeBuddy、Qwen Code：行为清单

出处 `docs/architecture/rust-rewrite/agents-and-messages.md`（含「必须保住的规则」里和这三家有关的几条）、旧版 `main` 的 `agent_status/claude_compat.rs`、`harnesses/{qoder,codebuddy,qwen}.json`。勾上表示写了测试（这里的或 `sdk/libs/agents` 的）。**这些测试还一次都没编过、没跑过**；也没在真 Qoder、CodeBuddy、Qwen Code 和真机的岛上跑过任何一条。

## 会话、提醒和审批

- [x] 这台电脑上没有几家的配置文件夹时插件不启动，不占内存；装上以后一分钟内自己启动。用户在设置里填过文件夹的照常启动（规矩和测试在内核 `needed.rs`、`tests/install.rs`）
- [x] 一个插件管三家：同一个会话列表，每行标是哪一家
- [x] 钩子事件得出 空闲 / 工作中 / 等你 / 做完
- [x] 审批卡：允许、拒绝、回终端处理；没有默认放行
- [x] 审批卡只在它们自己要问的时候出（`PermissionRequest`）
- [x] 没装钩子也从各家的 `projects/` 列出最近一天的会话（Qoder 照 Claude 的记录、CodeBuddy 带 `payload` 的记录、Qwen 的 `chats/`）；子代理的文件不列
- [ ] 读到的会话按三家真实记录核对过：这里的记录样子照旧版解析器写的，没有真样本
- [ ] 进程被杀、没发 `SessionEnd` 时马上变完成：没有进程检查
- [ ] 模型、上下文占用、子代理、待办、读会话记录、改了哪些文件
- [ ] 发消息、打断、新建会话；归档、置顶、改名；手机；远程电脑
- [ ] 回复标记写进 `AGENTS.md`、`CODEBUDDY.md`、`QWEN.md`
- [ ] 订阅额度

## 钩子安装

- [x] 只在用户点了以后写；只给这台电脑上装了的那几家写
- [x] 只动自己的条目，别的键和钩子保留；移除时一字不差
- [x] 读不懂的 `settings.json` 不写
- [x] 接管旧版浮屿的钩子，先另存原文件；移除时放回
- [x] Qoder 的国际版和国内版两个文件夹都认
- [x] 设置里选的文件夹；钩子带来的各家环境变量
- [x] 这些环境变量真能带到：`QODER_CONFIG_DIR`、`QODERCN_CONFIG_DIR`、`CODEBUDDY_CONFIG_DIR`、`QWEN_HOME` 中继都带
- [ ] `SessionStart`、`SessionEnd`、`PostToolUse` 三家都认：旧版没装这几个，没在真程序上核对

## 「在岛上批准」开关

- [x] 页上有开关，默认开；关掉后岛上已经出的卡交回终端，以后的请求不接（按没装钩子处理），钩子一个字不改（共用行为，测试在 `agent-droid`）
- [x] 旧版里这个开关没开过的人，搬过来是关的；旧数据读不出也按关（共用行为，测试在 `agent-droid`）
