# opencode、MiMo Code：行为清单

出处 `docs/architecture/rust-rewrite/agents-and-messages.md`（含「必须保住的规则」里和这两家有关的几条）、旧版 `main` 的 `agent_status/opencode.rs`、`opencode_plugin.rs`、`mimo.rs`、`hooks/fuyu-opencode-plugin.js`、`agent_approval/opencode.rs`。勾上表示写了测试（这里的或 `sdk/libs/agents` 的）。**这些测试还一次都没编过、没跑过；`fuyu-relay.js` 也没在任何 JavaScript 运行时里跑过**；没在真 opencode、MiMo Code 和真机的岛上跑过任何一条。

## 会话、提醒和审批

- [x] 这台电脑上没有几家的配置文件夹时插件不启动，不占内存；装上以后一分钟内自己启动。用户在设置里填过文件夹的照常启动（规矩和测试在内核 `needed.rs`、`tests/install.rs`）
- [x] 一个插件管两家：同一个会话列表，每行标是哪一家
- [x] 插件上报得出 空闲 / 工作中 / 等你 / 做完 / 出错 / 结束；用户打断回到空闲
- [x] 审批卡：允许、拒绝（带理由）、回终端处理；没有默认放行
- [x] 审批卡上的「总是允许」：按 opencode 给的 `always` 列出规则
- [x] 提问在岛上作答
- [ ] 在终端里已经答了就收掉卡（插件里做了：中止上报进程；没有能跑 JavaScript 的测试）
- [ ] 子会话不单独成行，它的审批记在父会话上（插件里做了，同上没有测试）
- [ ] 提问里 `custom: false` 时不给「其他回答」（卡片一直有这个输入框）
- [ ] 不开插件也列出过去的会话（读各自的 SQLite）：共用库扫描只给 `fs`，要给 `Harness` 加按 `db/v1` 读的办法
- [ ] opencode 2.x：它不走插件钩子，要轮询它的后台服务（旧版运行时 1.5 秒、空闲 5 秒）
- [ ] 进程被杀、没发结束事件时马上变完成：没有进程检查
- [ ] 模型、上下文占用、读会话记录、改了哪些文件
- [ ] 发消息、打断、新建会话；归档、置顶、改名；手机；远程电脑
- [ ] 回复标记写进 `AGENTS.md`

## 插件文件的安装

- [x] 只在用户点了以后写；只给这台电脑上装了的那几家写
- [x] 文件名用 `fuyu-relay.js`，不和旧版的 `fuyu-island.js` 同名
- [x] 接管旧版：旧文件换成什么都不做的空插件，原文件另存；移除时一字不差放回
- [x] 别人写的同名文件不动
- [x] 移除和停用时删掉我们写的；用户在里面加的行留着
- [ ] `FUYU_AGENT_STATUS=off` 时插件什么都不做（写在插件里，没有能跑它的测试）
- [x] 设置里选的文件夹；钩子带来的 `XDG_CONFIG_HOME`、`MIMOCODE_HOME`、`XDG_DATA_HOME`
- [ ] 这三个环境变量真能带到：`XDG_CONFIG_HOME`、`MIMOCODE_HOME` 中继带了，`XDG_DATA_HOME` 还不在 `sdk/cli/src/relay.rs` 的 `FOLDERS` 里

## 「在岛上批准」开关

- [x] 页上有开关，默认开；关掉后岛上已经出的卡交回终端，以后的请求不接（按没装钩子处理），钩子一个字不改
- [x] 旧版里这个开关没开过的人，搬过来是关的；旧数据读不出也按关
