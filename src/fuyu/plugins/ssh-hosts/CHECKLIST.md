# SSH 主机和隧道：行为清单

出处 `docs/architecture/rust-rewrite/agents-and-messages.md`「AI 代理：远程电脑」、`docs/architecture/rust-rewrite/data-and-contracts.md` 4.2 / 6 / 17、`docs/architecture/rust-rewrite/features/agents.md`「ssh-hosts」与接口表、`docs/architecture/rust-rewrite/features.md` 第 3 批 `ssh-hosts`。勾上表示新版已做到并有用假服务写的测试；缺开发包能力或未在真机核实的不勾，写清缺什么。

## SSH 主机名单

- [x] 候选主机来自 `~/.ssh/config` 里不带通配符的 `Host`（含空白、`=` 分隔、双引号包裹，忽略 `Match`，自动去重）加自己添加的主机与已保存的主机（有测试）
- [x] 大份 `~/.ssh/config` 按块读取并经 `Pace` 分轮解析，单条消息不超计算量；`~/.ssh` 目录变化时自动重读（有测试）
- [x] 自己加的主机最多 16 台；显示名空着时用主机地址；名字 1–64 位 `[A-Za-z0-9._@-]`、不以 `-` 开头、不全是 `.`；地址 1–253 位 `[A-Za-z0-9._:-]`、不以 `-` 开头；用户名 1–32 位 `[A-Za-z0-9._-]`、不以 `-` 开头；端口 1–65535（有测试）
- [x] 同名再加就是替换；打开的主机最多 8 台，未满 8 台时新加主机自动打开；只有自己加的主机能删除，删除时一并从打开名单去掉（有测试）
- [x] 目标推导：自己加的主机拼成 `[user@]host` 与端口（界面展示 IPv6 地址加方括号），`~/.ssh/config` 的主机用原别名（有测试）
- [x] 从 `ssh -G` 输出生成插件数据目录下的 `ssh/<主机>.conf`：去掉用户原有的端口转发、TTY、ControlMaster 等 21 项干扰指令，`ProxyJump` 转成带 `ClearAllForwardings=yes` 的 `ProxyCommand`（末跳带端口加 `ssh://`），可附带反向转发端口（有测试）
- [x] 没有主机时显示空状态说明与添加入口；读取配置出错时显示原因与重试按钮（有测试）

## SSH 代理隧道

- [x] 本地代理设置 `localProxy`（默认 `auto`，可选 `auto`、`clash-verge`、`v2rayn`、`custom`，不认识的值回退 `auto`）与 `customPort`（默认 `7897`，1–65535，越界回退 `7897`），均只留本机不同步（有测试）
- [x] 自动查找本地代理候选顺序：Clash Verge 配置（`clash-verge.yaml` 的 `mixed-port`、`verge.yaml` 的 `verge_mixed_port`）→ 正在运行的 `v2rayN` 配置（进程目录或应用配置目录下的 `guiConfigs/guiNConfig.json`）→ 系统回环代理（`net/v1` `proxy_for` 及 macOS `scutil --proxy`，只认 `127.0.0.1` 与 `localhost`）→ 默认端口 `7897` → `10808`；选 Clash Verge 或 v2rayN 时也先读其配置再回退默认端口（有测试）
- [x] 每 15 秒复查本地代理，端口变了就按新端口重连已开启的隧道；可一键复制当前本地代理地址 `127.0.0.1:<端口>`（有测试）
- [x] 隧道名单最多 32 台，远程端口 1024–65535；关掉开关保留端口，清空端口删掉该台隧道记录（有测试）
- [x] 开启隧道或改已开隧道的端口前，先经 `ssh`（`BatchMode=yes`，免密、不弹密码框）跑 `ss -ltn` / `netstat -ltn` 查远端端口；已被占用或无法检查（含既无 `ss` 也无 `netstat`）时在该主机行内询问用户是否仍要开启（有测试）
- [x] 隧道 `ssh` 参数为 `-N -T -v` 加 `BatchMode=yes`、`ConnectTimeout=10`、`ServerAliveInterval=10`、`ServerAliveCountMax=3`、`ExitOnForwardFailure=yes` 与 `-R 127.0.0.1:<远程端口>:127.0.0.1:<本地端口>`，远端只在回环地址监听，界面提示多人共用服务器的风险（有测试）
- [x] 展示未开启、先填端口、检查端口中、连接中、已连接、端口被占用、出错（附原因）各状态；开启后给出可一键复制的 `export http_proxy=… https_proxy=… HTTPS_PROXY=…`（有测试）
- [x] 断开后按 5、10、20、40、80、120 秒退避重连（上限 120 秒），曾连通且稳定满 60 秒后故障计数归零（有测试）

## 必须保住的规则

- [x] 规则 1（远程电脑规则 1 / 数据规则 1）：旧主机名单 `agent-remote-hosts.json` 或隧道名单 `ssh-tunnels.json` 损坏或读不出时，绝不覆盖、绝不当空完成迁移，原样保留并在页面写明原因与文件名，下次或点重试再读；允许 BOM，空文件算空列表（有测试）
- [x] 规则 2（远程电脑规则 2 / 数据规则 47）：两次改动或两台主机的端口检查先后返回时，插件状态在单实例内按序更新，两处改动都保留不互相冲掉（有测试）
- [x] 规则 10（远程电脑规则 10）：`ssh` 输出过滤 `Authenticated to `、`Transferred: `、`Bytes per second: `、`debug`、`OpenSSH`、`**`，断开后显示真正的断开原因而不是传输统计（有测试）
- [x] 规则 11（远程电脑规则 11）：检查远端端口期间关掉该主机开关，旧检查返回后绝不再自己打开（有测试）
- [x] 规则 12（远程电脑规则 12）：两台主机的端口占用/未检出提问各自独立、互不顶掉；端口输入框填错时照样能关掉该主机开关并保留原端口（有测试）
- [x] 规则 23（远程电脑规则 23）：`ssh -G` 里带空格的路径（Windows 用户目录、密钥文件、macOS 1Password agent 等）自动加双引号并转义反斜杠，`userknownhostsfile` / `globalknownhostsfile` 多路径逐个加引号，不带空格的原样写出（有测试）
- [ ] 远程电脑规则 3–9（每 3 秒拉取远程会话、转发失败退回只看会话、远程审批端口文件与签名、时钟差提示、远程装钩子）：归 `agent-remote` 与 `agent-approval` 插件
- [ ] 远程电脑规则 13–22（`cc-connect` 版本校验、可信路径、BOM 配置、飞书扫码、远程项目配置）：归 `cc-connect` 插件

## 数据迁移与界面通用要求

- [x] 首次启动经 `legacy/v1` 和 `fs/v1` 只读导入旧版 `agent-remote-hosts.json`、`ssh-tunnels.json`（跳过单条不合规或重复的隧道记录）及 `plugins-v3/plugins.yml` / `builtin-switches.json` 里 `ssh-tunnel` 的 `localProxy`、`customPort` 设置；重复启动不重导、不盖新版已有数据（有测试）
- [x] 大份旧数据分块经 `Pace` 导入，完成后请求 `start_afresh` 归还撑大的内存（有测试）
- [x] 中英两份文案键完全一致，中英文界面渲染均无漏译键名或未替换占位符（有测试）
- [x] 宽窗口与窄窗口自适应排版，主机数量很多时走按需分页列表与搜索筛选，节点数和消息体积不超上限（有测试）

## 缺能力或待主程序接上的条目

- [ ] 对外提供 `ssh-hosts/v1` 服务：`sdk/contracts/` 里还没有定义 `ssh-hosts/v1` 契约，按规矩不改 `sdk/`、也不自造假契约冒充；名单与目标推导已在插件内备好，等契约加入 `sdk/contracts/agents` 后接上
- [ ] 常驻看管 `ssh -N` 子进程、流式读 `remote forward success` 切到「已连接」、插件换实例不断连、关隧道或退出时当场结束进程：`process/v1` 目前只有跑完才返回的 `run`（最长 1 小时，无按行流式输出、无 `kill`、调用随实例结束），缺 `process` 的 `spawn` 和 `kill` 能力
- [ ] 核实本机代理候选端口是否真有程序在监听：沙箱内不能直连本机原始 TCP 端口，`process/v1` 也还没有 `ports` 能力，目前按配置候选优先级选取端口，未做本机监听探测
- [ ] 在设置窗口里画出 `settings.page/v2`：清单已声明 `settings.page/v2` 并实现表单视图，主程序在 M3 前还不画插件自定义设置页（岛上 `island.page/v2` 页面已可完整操作）
- [ ] 升级前备份纳入新版插件状态：归主程序备份模块

## 旧代码的修复与功能提交

| 提交 | 内容 | 状态 |
|---|---|---|
| `74994691e` | `ssh -G` 输出里路径带空格时生成的配置连不上（单值与多路径已知主机逐个加引号） | 有测试 |
| `4f4ad4c51` | `agent-remote-hosts.json` 或 `ssh-tunnels.json` 损坏/读不出时不覆盖原文件并报错，支持 BOM 与空文件 | 有测试 |
| `2167e4dae` | 同时改两处远程主机或同时开两条隧道时不丢改动 | 有测试 |
| `811d51f59` | 重要配置落盘后再改名替换 | 新版没这回事（状态归主程序存储，配置文件走 `fs/v1` 原子写） |
| `6edd08e34` | 隧道断开原因不被末尾的 `Transferred` / `Bytes per second` 传输统计盖掉 | 有测试 |
| `866390122` | 检查端口期间关开关不复开、两台主机端口提问互不顶掉、端口填错时仍能关开关 | 有测试 |
| `c60ea618e` | 拒绝全由点号组成的 SSH 主机别名（`.`、`..`、`...`）；提示多人共用服务器的端口风险 | 有测试 |
| `bc215e409` | macOS 上检测 Clash Verge / v2rayN 配置与 `scutil --proxy` 系统代理 | 有测试；常驻进程组收尾缺 `process` `spawn`/`kill`，已加条目 |
| `9979c10a5` | `localProxy`、`customPort` 缺省与越界回退及旧版设置迁移 | 有测试 |
| `317f2fc11` `71db83959` | SSH 主机和隧道报错按当前中英文语言显示 | 有测试 |
| `e4e37b147` | 文件读取与剪贴板复制失败时处理错误并提示 | 有测试 |
| `63617cb68` | 页面隐藏时不空跑界面轮询定时 | 有测试（无界面轮询，15 秒代理复查在无开启隧道且页面隐藏时自动停订） |
| `39db249f8` | 旧版 Tauri 并发锁与原子写 | 新版没这回事（单实例消息串行 + 主程序存储） |
| `8fcd7e158` `42d1dbaa6` | 旧版 React 设置页脚注折叠成信息图标 | 新版没这回事 |
| `7f4cee3b6` | `island_config` 剥离用户配置里的转发和终端选项、`ProxyJump` 转 `ProxyCommand` | 有测试（远程会话与令牌部分归 `agent-remote`） |
| `73a3b6eda` | 自动查找本机代理端口；远端端口无法检查时询问用户 | 有测试 |
| `504ea4fe8` | SSH 反向代理隧道、1024–65535 端口校验与 `export` 命令生成 | 有测试 |
| `fa5fc287f` `34deeb50c` | `~/.ssh/config` 主机解析、自定义主机增删校验、启用 8 台与添加 16 台上限 | 有测试 |
| `0908cda6e` `df13e1fe9` `7b2dac27f` `e18a90dd6` `2bcd73895` | 远程审批令牌与签名、时钟差提示、远程会话拉取与钩子安装 | 新版没这回事（归 `agent-remote` 与 `agent-approval`） |

## 大小

`plugin.wasm`：569,893 字节（556.5 KiB，低于 600 KiB / 614,400 字节上限）。

## 真机

- [ ] 真机：读取本机 `~/.ssh/config` 列出主机，修改文件后列表自动更新
- [ ] 真机：在主程序接上 `process` 常驻进程后，开启一条反向隧道并在远端用 `export` 命令经本机代理联网
