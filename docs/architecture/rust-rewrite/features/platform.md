---
status: accepted
last_reviewed: 2026-12-23
---

# 平台和杂项怎么拆

> 状态：2026-12-23 用户已点头，是 [PRD](../prd.md) 的细节。只读代码得出，新版的代码一行都没写，也没跑过。
>
> 2026-12-23 按 `main` 的 `1493e86c2` 核对。总表在[功能拆分总表](../features.md)，这里写理由、数字和难点。
>
> 行数写成「Rust / JS / 界面」。Rust 去掉单独的测试文件和文件末尾的内联测试；JS 只数 `.mjs`；界面数 `.ts`、`.tsx`、`.css`。
>
> 路径简写：核/ = `src/desktop/tauri/crates/fuyu-kernel/src/`，壳/ = `src/desktop/tauri/src/`，箱/ = `src/desktop/tauri/crates/`，基/ = `packages/plugin-base/src/`，市/ = `src/desktop/ui/features/updater/host/`，界/ = `src/desktop/ui/`，装/ = `src/desktop/tauri/windows/installer.nsi`。「数据清单」是 [data-and-contracts.md](../data-and-contracts.md)，后面的数字是它的节号。

## 一页结论

1. **这一组 40 条：29 条进主程序，2 条做成插件，9 条不要。** 主程序里没有一条是功能，都是让插件能跑、能装、能退的底子。外壳自己的活（窗口、收起条、贴边这些）见[外壳](../shell-framework.md)；开发包、作者工具、市场流水线另算，见[功能拆分总表](../features.md)。
2. **现有的 JS 平台代码 26,443 行、152 个文件，近一半不要。** 不要 12,621；用 Rust 重写进主程序 13,382；跟本机接口走 314；变成开发包里一段代码 126。逐个文件见[后面的表](#那-26443-行-js逐个文件)。
3. **没有内置功能以后，断网、包坏了都没有东西可退。** 安装包也不带官方插件，都从市场下载。所以下不全的时候要说清楚、能重试、能退回，见[第一次启动、升级、没联网](#第一次启动升级没联网)。
4. **市场索引另起一份 `index.v4.json`**，不和旧版共用，见[市场索引](#市场索引为什么另起一份)。
5. **两个插件进程**：官方插件一个，第三方插件一个，没装第三方就不起。接口和待遇都一样。分开只为了第三方弄崩引擎时，剪贴板、待办不跟着没。空进程占 0.4 MB。它们还兼一件事：主进程自己崩了，由插件进程把它拉起来。
6. **插件 id 是对外格式。** 数据文件夹、密钥名、快捷键、深链都用它拼。旧版 28 个官方插件的 id 照旧；33 个内置功能改叫 `@fuyu/<原来的 id>`；几个合成一个的，旧 id 留作别名。对照表一直带着，不删。
7. **旧版存在网页里的数据，新版自己去读文件。** 喝水、习惯、便签、快捷启动只存在网页存储里（数据清单 3.2）。旧版更新前的备份不一定全：在旧版里点「安装」的有完整一份；后台自动装的只备份了 `settings.json` 里有的（壳/system/update_background.rs:166）；手动跑安装包什么都不备份。Mac 上是 SQLite，Windows 上是 LevelDB。能不能读出来还没试，是 [M0 第 9 样](../../history/rust-rewrite-m0-spikes.md)。怎么搬、怎么退，见[从旧版搬数据](#从旧版搬数据migrate)。
8. **「没有权限」只管插件。** 从外面来的照旧要点一下：网页链接装插件或导入动作、手机新建会话、脚本改剪贴板、导入来的动作第一次运行、第一次把图发给云端。这些防的是外人。

用户 2026-12-23 定的（安装包不带官方插件，跳过引导的装默认那套，第一版不带哪些，不是 Rust 的五样东西都留），见 [PRD「你定的」](../prd.md#你定的)。

## 怎么拆

「归哪」是主程序里的块，目录见[目录结构](../layout.md)。批次对应的里程碑：第 1 批在 M1、M2，第 2 批在 M3，第 3、4 批在 M4。大小按重写的工作量：S 几百行，M 一两千行，L 三千到八千行，XL 更多。

### 进主程序的和做成插件的

| 名字 | 做什么 | 归哪 | 现有行数 | 大小 | 批 |
|---|---|---|---:|---|---|
| `plugin-kernel` | 插件内核 | kernel | 5,129 / 5,104 / 1,104 | L | 1 |
| `sandbox` | 插件进程 | sandbox | 1,343 / 120 / 0 | L | 1 |
| `safe-mode` | 安全模式、出错停用、二分排查 | market、kernel | 327 / 938 / 942 | M | 1 |
| `plugin-settings` | 插件的设置和小存储 | kernel | 50 / 1,231 / 1,774 | M | 1 |
| `settings-store` | 主程序自己的设置 | kernel | 2,407 / 504 / 1,890 | M | 1 |
| `commands` | 命令、快捷键、命令视图、按类型找命令 | kernel、`sdk/view` | 1,212 / 3,689 / 899 | L | 1 |
| `island-arbiter` | 岛面仲裁：谁能占收起条、弹横幅、变色 | shell | 1,107 / 3,636 / 6,777 | L | 1 |
| `plugin-windows` | 插件的独立窗口 | shell | 4,003 / 943 / 678 | M | 3 |
| `system-caps` | 系统能力的入口：截屏、键鼠、识字、声音、窗口、通知、跑程序 | system | 4,580 / 2,002 / 104 | XL | 1 |
| `secrets` | 密钥 | system | 328 / 73 / 0 | S | 1 |
| `biometrics` | 指纹、面容验证 | system | 349 / 123 / 0 | S | 4 |
| `network` | 联网：代理、系统证书、GitHub 加速 | system | 2,916 / 1,025 / 904 | L | 1 |
| `plugin-install` | 从本机的文件装、换新、卸插件 | market | 0 / 3,088 / 0 | M | 1 |
| `market` | 逛市场和自动更新插件 | market | 0 / 4,899 / 4,017 | L | 3 |
| `first-install` | 第一次启动时把插件下齐 | market | 0 / 0 / 0 | M | 3 |
| `plugin-manager` | 插件页：开关、详情、诊断、换谁当家 | market、shell | 0 / 0 / 5,959 | L | 2 |
| `app-updater` | 主程序自己的更新 | market | 2,710 / 0 / 2,560 | L | 3 |
| `update-backup` | 升级前的备份、恢复、退回旧版 | market | 1,701 / 0 / 565 | L | 2 |
| `migrate` | 从旧版搬数据，退回时按旧格式写一份 | migrate | 新做 | L | 2 |
| `app-entry` | 启动、单实例、深链、双击文件、命令行参数 | shell | 2,145 / 107 / 83 | M | 1 |
| `shell-integration` | 系统右键、打开方式、拖文件进岛 | system、shell | 679 / 69 / 1,117 | M | 3 |
| `autostart` | 开机自启 | system | 273 / 0 / 31 | S | 2 |
| `home-dir` | 家目录、换位置、锁、文件权限 | kernel | 1,460 / 0 / 141 | M | 1 |
| `diagnostics` | 日志、崩溃记录、插件动过什么、复制诊断信息 | kernel | 2,380 / 0 / 593 | M | 1 |
| `profile` | 配置包 .fuyu-profile | market | 825 / 0 / 676 | M | 4 |
| `uninstall-cleanup` | 卸载清理 | market | 408 / 0 / 0 | M | 3 |
| `cli` | 命令行里给 AI 用的部分（`mcp`、`activity`、`health`） | `sdk/cli` | 1,701 / 0 / 0 | S | 3 |
| `onboarding` | 首次引导和「这版有什么新」 | shell | 566 / 0 / 10,426 | L | 3 |
| `dev-mode` | 开发版身份、热重载、开发日志、岛屿实验台 | kernel | 1,255 / 2,276 / 588 | M | 1 |
| `local-api` | 本机接口 | 插件 | 2,742 / 317 / 876 | M | 3 |
| `about` | 关于：贡献者和交流群 | 插件 | 0 / 0 / 6,014 | S | 4 |

**装插件和更新分三截做**，块都是 market：

| 批 | 做什么 | 哪几条 |
|---|---|---|
| 1（M1） | 从本机的 `.fuyu` 文件或文件夹装、换新、卸。只有命令，没有页面。换新之前先拷一份它的数据 | `plugin-install` |
| 2（M3） | 插件页，升级前的备份和退回 | `plugin-manager`、`update-backup` |
| 3（M4） | 先做索引、下载、验签，再做第一次启动时把插件下齐，然后是冷静期、撤销、逛市场的页，主程序自己的更新。索引和上架的包由市场流水线出，也在这一批，先只收官方插件 | `market`、`first-install`、`app-updater` |

**下载和验签最晚 M4 末要能用**：安装包里没有插件，M5 的预览版全靠它。

M1 到 M3 没有自动更新，主程序的新包靠手动换，插件从文件装。

### 不要的

| 名字 | 是什么 | 现有行数 |
|---|---|---:|
| `node-host` | Node 宿主：下载 Node、线程池、受限宿主、锁死接口 | 2,644 / 7,712 / 351 |
| `webview` | WebView 相关：显卡兼容、内存、恢复、缩放、插槽加载 | 1,699 / 3,795 / 1,935 |
| `permission-grants` | 权限声明、授权文件、授权弹窗、访问记录 | 1,584 / 761 / 1,860 |
| `old-migrations` | 更早版本的搬家：改名、第 2 版插件、内置转市场 | 2,427 / 1,553 / 973 |
| `plugin-accounts` | 替插件做网页登录（OAuth） | 390 / 126 / 0 |
| `macos-widgets` | Mac 原生小组件 | 1,702 / 376 / 0 |
| `plugin-try` | 市场里先试再装 | 168 / 118 / 216 |
| `team-market-sources` | 团队自己的市场 | 0 / 579 / 267 |
| `error-reports` | 插件报错上报 | 0 / 173 / 81 |

以上合计 53,210 / 45,337 / 54,401 行。

### 算在别处的

| 旧的 | 去了哪 |
|---|---|
| 岛的窗口、收起条、贴边、动画、侧边翼、托盘卡、设置窗口这些 | 主程序的 shell，见[外壳](../shell-framework.md) |
| 桌面组件的布局和归属（329 / 503 / 364） | 和窗口、玻璃合成一条「桌面组件画布」，归 shell，见[媒体和消息](media-messages.md) |
| 主题市场、自定义字体 | 归主程序。它们是没有代码的数据包，走同一个市场，见[媒体和消息](media-messages.md) |
| 接外面的 MCP 工具 | 第 5 批，第一版不做，见[截图和 AI](capture-ai.md) |
| 手机能做什么、手机新建会话的次数限制（2,923 / 255 / 338） | 并进手机远控，见 [AI 代理](agents.md) |
| 审批和提问里的 `ask_user`（核/local_api/ask.rs 117 行、核/local_api/ask_store.rs 248 行） | 归审批插件，见 [AI 代理](agents.md) |
| 防睡眠 | 单独一个插件 `keep-awake`，第 2 批，见 [AI 代理](agents.md) |
| 手动导出导入、按时备份、挑选和预览配置包的界面 | `backup` 插件，见[效率工具](productivity.md) |
| 新建和编译插件的命令、模板、`fuyu relay`、市场流水线 | 开发包和工具，见[功能拆分总表](../features.md) |

界面组件和岛的框架不在这组，见[界面组件](../view-components.md)和[外壳](../shell-framework.md)。

## 那 26,443 行 JS，逐个文件

范围是 基/host/ 和 基/app/。没写 `app/` 的都在 `host/`，数字是行数，`…` 是 `app/islandSurface`。类型声明 `.d.mts` 另有 1,102 行，跟着各自的文件走。

| 去处 | 管什么 | 行 | 文件 | 怎么办 |
|---|---|---:|---|---|
| kernel | 服务、订阅、接入点 | 1,303 | services 399, service-interest 174, app/extensions 398, app/extensionsHelpers 332 | 重写。小样的整个内核才 570 行 |
| kernel | 启停、状态、定时、更新交接 | 2,325 | kernel 391, main 396, lifecycle 260, upgrade 185, status 186, idle-unload 177, timer 203, usage 162, logs 25, locale 40, data 22, sources 198, origin 40, reload 40 | 重写。`timer` 里写死的 21 个「不许放慢」的插件名改成插件自己标「准点」 |
| kernel | 插件名单 | 538 | plugins-file 338, plugins-file-sanitize 80, switch-recovery 120 | 思路照搬，文件换成 JSON 加一份备份；旧 `plugins.yml` 只在搬家时读一次 |
| kernel、`sdk/view` | 命令和命令视图 | 1,466 | commands 370, keybinding-overrides 38, app/intents 347, command-views-host 321, command-view-check 390 | 重写；校验并进界面树的类型 |
| kernel | 设置、存储、数据文件 | 1,010 | plugin-config 318, plugin-data-file 77, config-schema 91, plugin-storage 355, data-file 111, atomic-write 58 | 重写。备份和「读不出就不写」照搬，补上落盘 |
| kernel、market | 出错、安全模式 | 690 | gate 298, diagnose 282, fault-notice 110 | 重写。依赖都是软的，诊断里「在等谁」那一大类没有了 |
| shell | 岛面、托盘卡片、打开设置 | 3,524 | app/islandSurface 399, …Ambient 230, …AmbientParse 195, …Arbitration 198, …Attention 107, …Common 392, …InterruptValidate 327, …Interrupts 279, …Media 264, …PageOwnership 73, …Validate 258, …VisualGate 113, app/island 229, app/activities 157, app/tray 212, app/settings 91 | 重写，规则和数字照搬，一半是参数检查，交给类型 |
| shell | 独立窗口、深链 | 862 | windows 400, windowsHelpers 245, windows-carry 110, app/uri 107 | 重写 |
| system | 密钥、指纹、跑程序、放声音 | 706 | secrets 73, biometrics 123, app/process/process 125, app/process/run 115, app/sound 270 | 重写；音效包和事件名归 AI 会话的插件 |
| sandbox | 管道 | 120 | rpc 120 | Rust 那头已有，换成小样的批量消息 |
| kernel | 开发工具 | 838 | dev-log 289, dev-reload 106, dev-calls 102, dev-listening 35, perf 207, app/testing 99 | 重写成 `fuyu plugin dev`（`sdk/cli`）和开发包里的假主程序 |
| 插件 `local-api` | 给 AI 的工具 | 314 | app/mcp-tools 239, app/agent-text 75 | 跟本机接口走。藏在文字里的不可见字符照旧要拦 |
| `sdk/plugin` | 网页登录 | 126 | accounts 126 | 变成一段现成代码 |
| 不要 | 多进程、线程池、受限宿主 | 4,222 | worker-child 362, worker-faults 273, worker-lockdown 144, worker-lockdown-loaders 118, worker-messages 95, worker-pool 334, worker-remote-link 83, worker-slot 335, worker-stall 98, worker-sync 162, peer 319, peer-link 320, isolated-hub 398, tiers 165, tier-moves 95, sockets 236, app/remote-extensions 233, app/remote-forwards 22, app/remote-seam-specs 320, app/remote-seams 110 | 沙箱天生分开 |
| 不要 | 锁死 Node 的接口 | 1,268 | fs-guard 138, fs-path 333, import-guard 83, module-hooks 7, primordials 18, object-keys 18, plugin-context 327, share 21, versioned 123, rust 200 | 没有 Node |
| 不要 | 联网闸门、代理、证书 | 1,932 | net-client-req 266, net-gateway 313, net-guard 199, net-hop 120, net-policy 310, http 111, proxy 287, proxy-tunnel 167, trusted-roots 120, system-roots 39 | 请求都由主程序发；代理和 PAC 已有 Rust 版 |
| 不要 | 权限、访问记录 | 761 | access 354, access-kernel 94, official-option 29, service-policy 258, service-callers 26 | 不设权限。只留一条：第三方的服务名带作者前缀 |
| 不要 | 内置插件、内置转市场 | 1,302 | builtins 266, builtin-migration 270, builtin-migration-files 263, builtin-migration-owner 75, builtin-migration-watchdog 226, builtin-migration-yml 163, app/renamedBuiltins 39 | 没有内置了。「新的 60 秒没起来就退回旧的」这条留给插件更新用 |
| 不要 | 给网页窗口送界面 | 731 | clients 332, client-sources 76, client-only 3, window-shells 38, window-tokens 49, plugin-window-calls 101, app/client 7, app/desktopShell 58, app/island-service 39, app/settings-service 28 | 没有网页 |
| 不要 | 只有 JS 才要的胶水 | 1,126 | owner 41, kernel-loaders 267, activation 213, seams 32, blame 25, index 35, sources-key 1, app/host 61, app/protocol 12, app/interfaces 179, app/pluginNames 16, app/builtinSeam 244 | 「什么时候启动」不用写了：来了消息就起 |
| 不要 | 调试 Node 用的 | 548 | memory 237, source-map 65, dev-console 211, dev-stack 35 |  |
| 不要 | 没有插件在用的 | 731 | app/macosWidgets 376, app/process/archive 90, app/process/python 122, app/process/store 143 |  |

`packages/` 下别的代码：

| 哪块 | 怎么办 |
|---|---|
| 基/client/（网页那头的加载器和组件，`.mjs` 3,168 行） | 不要 |
| 基/testing/（测试工具，890 行） | 改写进开发包 |
| `plugin-market`、`plugin-manifest` | 规则用 Rust 重写进 market |
| `plugin-view` | 变成 `sdk/view` |
| `plugin-services` | 变成 `sdk/contracts/<领域>/` |
| `plugin-cli`（10,526 行） | 用 Rust 重写成 `fuyu plugin` 命令，第 1 批 |
| `plugin-review`（2,338 行）和市场仓库的脚本（约 3,400 行） | 市场流水线，另做一套认 `.wasm` 的，第 3 批 |
| `mobile-relay`、`mobile-client`、`vscode-extension` | 跑在别处，不动 |

## 对外的格式，哪些必须原样

| 格式 | 怎么办 | 依据 |
|---|---|---|
| 本机接口 `/v1/…`、错误码、端口 39271、`local-api.json` 的字段和两个位置 | 一个字不改 | 核/local_api/routes.rs:63–126、核/local_api/config.rs:8、:64 |
| MCP：服务名 `fuyu`、10 个工具名、插件工具名 `<插件>__<工具>` | 不改。非官方的在插件名后面还带 12 位哈希 | 箱/fuyu-cli/src/tools.rs:58、核/local_api/plugin_tools.rs:66 |
| 命令行位置 `bin\fuyu.exe`（Mac 是 `Contents/MacOS/fuyu-cli`）和参数 `mcp` | 不改。绝对路径写在 Claude Code、Codex、Cursor 的配置里 | 核/agent_status/mcp_config.rs:85 |
| `fuyu://`：`market/install`、`action/install`、`action/import`、`plugin/…` | 四种都留。`widget/action` 没随正式版发布过，不留 | 数据清单 11 |
| 注册表：`Run\Fuyu`、`Classes\fuyu`、`.fuyu`、`.fuyuaction`、`Fuyu.File.Open`、`*\shell\Fuyu`、卸载项 `Fuyu` | 名字都不变，安装器才认得是同一个应用 | 核/system/startup.rs:15、核/shell_integration/plan.rs:3、装/ 76 行 |
| `latest.json`、官网和 GitHub 的地址、平台名、安装包文件名结尾、minisign 公钥 | 不改，旧版靠它升上来 | 核/system/update/channel.rs:10–13 |
| `.fuyu` 包 | 后缀、zip 规则、摘要和签名的前缀不变，里面换成 `plugin.wasm`。旧版双击会拒收，不会装坏；新版认出旧的 JS 包，写「要换新版」 | `packages/plugin-manifest/src/package.mjs`:98、`packages/plugin-manifest/src/executable.mjs`:3 |
| 设置备份、主题、`.fuyu-profile`、`.fuyuaction`、剪贴板导出 | 旧文件都要能导入；导出换新版本号 | 数据清单 14 |
| 密钥的服务名 `com.tixxin.fuyu.…` | 不变 | 核/plugin_kernel/secrets.rs:12 |
| 只开一份用的名字 `com.tixxin.fuyu-sim`，Mac 是 `/tmp/com_tixxin_fuyu_si.sock` | 换代的正式版沿用，不然新旧两版会同时开着抢快捷键和钩子。两版都装着时怎么办，见[新旧两版同时开](../two-versions.md)。M5 的预览版要能和旧版同时装，用自己的名字；钩子、47830 和 47821 两个端口、手机默认归旧版。钩子按家点「接管」换过来，手机放最后，见 [AI 代理](agents.md) | 壳/coexist/mod.rs:55、壳/dev_lane/beside.rs:72 |

## 第一次启动、升级、没联网

**做法**：安装包里只有主程序，一个官方插件都不带。插件都从市场下载，验过签名再装，走的是同一条路。没网时岛照常出来，写明缺哪几个，联网后自动接着装。

另备一份**离线插件包**：全部官方插件的 `.fuyu` 打成一份，每次发版一起出，单独下载，从文件装，签名照样要验。

| 情形 | 第一次启动时 |
|---|---|
| 新装，有网 | 引导里选身份，从市场下载，装好一个亮一个 |
| 新装，没网 | 岛照常出来，写明「还差几个，联网后自动装」，给两个按钮：重试、从文件装。选过的记下来，联网后接着装，不用再选一遍 |
| 新装，跳过引导 | 联网自动下默认那套：33 个内置功能里开着的 23 个对应的插件，装上并打开；关着的 10 个不装（`src/desktop/ui/features/builtins.json` 的 `defaultOff`）。下载时岛上写着进度，不留一个没有说明的空岛 |
| 老用户升级 | 读 `plugins.yml` 的开关，按「旧 id → 新 id」先下原来开着的，全装好才算搬完；几个合成一个的，有一个开着就开。关着的排在后面下，装上但不开，不算在「搬完」里。页面顺序照旧。下不全的，见[下面](#老用户升级下不全怎么办) |
| 老用户装过的第三方插件，还没有新版 | 原来的位置留一块灰的，写「这个插件还没有新版」，数据不动。有网就去新索引里找 |
| 下来的包坏了、验签不过、被杀毒软件删了 | 只跳过那一个，写清是谁，给三个按钮：重试、从文件装、打开下载页。别的照常装 |

- **主程序更新，先下好配套的插件，再换主程序。** 插件没下全就先不换，写明在等什么。用户自己下安装包装的，没有这一步，第一次启动时补下。用户自己卸掉的插件记下来，不再装回去。
- **能照搬的**：一次装多个包的那套（最多 32 个、合计 100 MB，一个坏了不影响别的，市/marketOfflineBatch.mjs:10–12）；身份对应哪些功能（界/windows/onboarding/personas.ts:59）；装一个亮一个的队列（界/windows/onboarding/marketInstallQueue.ts）。官方插件比 32 个多，离线插件包照这个上限要分批装。
- **要下多少**：全部官方插件约 8–16 MB，**没测**。算法是 77 个插件，每个按小样的 105–204 KB 算；大的插件会超过小样。默认那套比这个少。安装包只剩空壳，会比旧版小，目标看 [PRD](../prd.md#目标)。对照：0.4.1 的 Windows 安装包 23.5 MB；GPUI 空壳的 3.3 MB（[GPUI 实测](../../../investigations/performance/gpui-spike.md)）。
- **多久**：小样里 30 个插件 55 毫秒全起来（[内核小样](../../../investigations/plugins/rust-plugin-kernel-spike.md)）。下载、解压、验签都没测，时间多半花在下载上。
- **装完要清老文件**：安装器更新时只覆盖、不删旧资源（装/ 938–945 行）。`plugins-v3\host` 和 `plugins-v3\builtins` 会一直留着，新安装器要自己删。家目录里下载的 Node（`runtime/`）换代后也要删。
- **从 0.3.x 直接跳上来，第一版不带。** `latest.json` 只有一份，0.3.x 的岛也会直接拿到新版。发现只有 `com.focusd.island` 或第 2 版插件的数据时，不去搬，给一页提示「先装一次 0.4.x」。

### 老用户升级，下不全怎么办

这是最险的一环：旧版一行不动，它的更新器只会换主程序，不会先下插件。所以新版第一次启动时，一个功能都还没有。不说清楚，用户会以为功能没了。

1. **先下原来开着的，全装好才记「搬完」。** 装好一个能用一个，不等全部。
2. **没下全，岛上一直写着**：「还差 3 个：待办、日历、天气」，不自己消失。那几个功能原来的位置留着，写「正在下载」或「没下成」，不留空白。
3. **自动重试，也能手动点重试。** 断网、退出、关机以后接着下，下好的不重来。
4. **旁边一直有「从文件装」和「退回旧版」。** 数据写明还在：旧文件没动过，插件装上后再搬它那份。
5. **退回旧版也要下载旧版的安装包。** 没网时退不了，按钮上写明「联网后才能退回」。
6. **还没装上的插件，写给旧版的备份里不放它的文件**，不能写一份空的。旧版恢复时只换备份里有的（核/system/update_backup/restore.rs:271），别的留着原样，所以这时退回去，待办、笔记不会变空。
7. 第三方插件没有新版的，留灰块，不算在「还差几个」里。

## 市场索引为什么另起一份

**定法：新版用 `index.v4.json` 和 `revoked.v4.json`，同一个仓库、同样两把钥匙、同样的过期和序号规则。** 四个理由：

1. **旧版的市场会被塞满装不了的卡片。** 旧版把索引里每个插件都列出来（市/marketStore.mjs:303），装不了的画成「要新版浮屿」（市/marketStore.mjs:272）。约 77 个官方插件里，有约 60 个的 id 旧索引里没有，比现在能装的还多。
2. **一条不合格，旧版整份不要。** 旧版整份校验（`packages/plugin-market/src/documents.mjs`:34），`format` 不是 3 也不要（`packages/plugin-market/src/index-format.mjs`:43）。放一起的话，每上架一个新插件，都拿所有旧版用户的市场冒一次险。
3. **旧索引已经 900 KB**（12-23 签的那份，34 个插件、211 个版本，平均每版 4.3 KB），旧版每 6 小时整份下一次（市/index.mjs:13）。60 个新插件每个出一版，就多约 260 KB。
4. **反过来也麻烦。** 那 211 个版本全都只写了「不低于 0.3.x」，新版读旧索引得处处记着跳过 JS 包。

**做到哪、怎么上架、要用户做哪几步**，见[新版插件市场：怎么上架](../market-publishing.md)。

**代价**：流水线多签两份文件。旧索引不再加新插件，也要继续每天重签，不然 7 天后旧版的市场就空了（`packages/plugin-market/src/documents.mjs`:7）。

**新索引顺手改的**：

- 先取签名文件，和上次一样就不下正文。
- 每条多写四样：要哪一版契约、`.wasm` 多大、哪些目录是缓存、这一版改没改数据格式。
- 主题也并进来。
- **动作和推荐套装照样放在里面**，现在有 9 个动作、6 个套装。下载、更新、撤销由 market 管；动作装进去以后归 `actions` 插件；套装给首次引导用，一次装好一套。
- 撤销名单顶层多一个「主程序低于某版就先停第三方插件」，沙箱自己出漏洞时用。

## 主程序要新做的能力，和为什么

能力的全名单和方法见[系统能力](../system-capabilities.md)。这里只写这一组碰到的。

| 哪里 | 为什么插件自己做不了 | 主程序做什么 |
|---|---|---|
| 本机接口最多 32 个请求同时等按钮，每个最长 300 秒 | 旧做法一个请求一个线程，沙箱里没有线程 | `http-server`：收齐请求、给编号，答复最长能拖 11 分钟（最久的 `ask_user` 是 10 分钟，留一点余量）。登记时写好没人答时回什么，插件换新时重送。和审批用同一套 |
| 别的程序用命令把内容送进来 | 插件没有自己的程序可以被叫 | `http-server.from_command`，命令是 `fuyu relay <通道>` |
| 鼠标位置，每 33 毫秒看一次（壳/plugin_kernel/pointer_monitor.rs:26） | 会一直叫醒插件 | `input`：插件登记区域，只报进出 |
| 截图最大 10 MB（核/plugin_kernel/capture_service.rs:17），识图最大 6,400 万像素（壳/plugin_kernel/ocr_service.rs:18） | 像素搬不进去 | `screen`、`ocr`、`image`：只给编号 |
| 跑程序的输出，最多 16 MB（基/app/process/run.mjs:5） | 一次塞不下 | `process`：一段段送，插件停了程序也停 |
| 长连接、UDP | 沙箱里没有套接字，插件一换连接就断 | `net`：连接归主程序，插件换新时不断，收到的先排队 |
| 按快捷键弹岛 | 等插件会慢半拍 | 主程序先把岛弹开，内容后到 |
| 进度条、倒计时每秒在变 | 每次都叫醒插件费电 | 界面树里绑一路活数据，主程序自己画 |
| 到点必须响 | 插件可能正在更新、没起来 | `timer.at` 到点单：要弹的话、按钮、铃声登记时一起交上。单子存盘，主进程崩了重开也不漏 |
| 备份几十 MB 的数据库 | 正在写的时候拷会拷坏 | `db`：用 SQLite 自己的备份。别的文件先叫插件停笔，最多等 2 秒（初定） |
| 改过别的程序的配置，卸载时要还原 | 卸载时没有插件在跑 | `fs`：写文件时把「怎么撤」一起交上，写和记还原单一步做完，主程序照单撤 |
| 读网页存储搬家 | 那时还没有插件 | 只放在 migrate，不做成能力，搬完就用不上了 |

不算能力、但要新写的：第一次启动时把插件下齐、离线插件包的装、每个插件的内存和指令数、单个插件的备份和退回、每批消息的录和重放、插件动过什么的流水、主进程崩了由插件进程拉起、从旧版搬数据。

## 从旧版搬数据（migrate）

代码在 `app/migrate`，第 2 批（M3），大。只有主程序能做：搬的时候插件还没起来，而且一份旧文件常常要分给好几个插件。旧文件只读，**一个字不改**。

**怎么搬**

1. 赶在插件起来之前，先等「恢复备份」做完。
2. 网页存储和数据库先拷到临时文件夹，再从拷出来的那份读。直接打开会往里写东西，那就算改了旧文件。
3. 每个插件记一笔「搬过没有」，真写成了才记。哪个插件还没做出来、还没装，等它第一次装上时再搬它那份。
4. 有一样读不出来，就告诉用户是哪一样，下次启动再试。不当成空的。
5. 便携版没有人替它备份：第一次启动先把旧文件拷一份，再搬。

预览版导入一份旧版数据的副本，走的也是这一套。

**读哪些旧东西**

| 从哪读 | 里面有什么 | 怎么分 |
|---|---|---|
| `settings.json` | 43 个键，其中 `fuyu-settings` 有 328 个字段 | 照旧设置对照表，主程序留 202 个字段，其余跟插件走 |
| 旧版的网页存储 | 上面 43 个键的镜像，加一批只在这里有的 | 见下面两张表 |
| `todos.json` | 待办、计划、归档；今日笔记和笔记本 | 前三样给 `todos`，后两样给 `notes` |
| `clipboard-history.db`、`clipboard-images/` | 历史、收藏、图片；短语 | 短语给 `snippets`，其余给 `clipboard` |
| `clipboard-links.json` | 收藏的网址 | `snippets` |
| 家目录里别的文件 | 日历来源、中转名单、截图和贴图、主机名单、音效包、宠物、字体、同步身份这些 | 一个文件只有一个主人，照[数据清单](../data-and-contracts.md) 4.1–4.3 和 5 逐条分 |
| `plugins-v3/plugins.yml`、`builtin-switches.json` | 哪些开着、哪些关着 | 主程序的名单，见[上一节](#第一次启动升级没联网) |
| `plugins-v3/data/<插件 id>/` | 每个插件的设置、小存储和自己的文件 | 同一个 id 的新插件；`timer`、`actions`、`countdown`、`mobile-bridge` 的数据都在这里 |
| 系统钥匙串 | 密码和令牌 | 不搬，照原来的名字接着读 |

**旧版的网页存储在哪**

| 系统 | 位置 | 是什么 |
|---|---|---|
| Windows | `%LOCALAPPDATA%\com.tixxin.fuyu\EBWebView\Default\Local Storage\leveldb` | LevelDB，一个文件夹 |
| Windows 商店版 | 系统把它挪到了 `%LOCALAPPDATA%\Packages\<包族名>\LocalCache\` 下面，和安装版不是一份 | 同上 |
| Mac | `~/Library/WebKit/com.tixxin.fuyu/WebsiteData/Default/<随机名>/<随机名>/LocalStorage/localstorage.sqlite3` | SQLite。最近改的在旁边的 `-wal` 里，要一起拷 |

便携版的也在上面第一行那里，不在它的 `data\` 里。Mac 那两层文件夹名是随机的，靠旁边的 `origin` 文件认出哪个是浮屿的。

**只在网页存储里有的，这样分**

| 键 | 里面是什么 | 给谁 |
|---|---|---|
| `fuyu-daily-widgets` | 喝水、习惯、打卡、便签、日出日落的城市 | `daily-widgets` |
| 同一个键 | 番茄钟、专注分钟数 | `timer` |
| 同一个键 | 小卡片上的倒数日 | `countdown` |
| 同一个键 | 世界时钟的城市 | `world-clock` |
| `fuyu-quick-launch` | 快捷启动的格子 | `launcher` |
| `fuyu-search-pins`、`fuyu-search-fallbacks`、`fuyu-search-usage` | 搜索的固定项、兜底项、常用 | `search` |
| `fuyu-actions-island` | 放在岛上的动作 | `actions` |
| `fuyu-timer-recents` | 最近用过的时长 | `timer` |
| `fuyu-cc-connect-remote-paths` | 远程电脑上的路径 | `cc-connect` |
| `fuyu-position`、`fuyu-collapsed-gestures`、`fuyu-tray-plugin-cards` | 岛的位置、收起条手势、托盘卡片 | 主程序的 shell |

依据是数据清单 3.2 和界/features/daily-widgets/dailyFormat.ts。那一节里的迁移记号、缓存、窗口之间递话的键都不搬；防重复提醒的记录跟各自的插件走。

**旧设置对照表**归它。做成数据，三处共用：第一次搬家、导入旧备份、导入旧配置包。加一条检查：328 个字段、43 个键和上表这些键都要有去处，写「不要」也算。

### 退回旧版

旧文件没动过，程序退得回去。升级以后新记的东西，靠一份旧版认得的「升级前备份」带回去：旧版一打开，看到有东西等着恢复，就自己恢复。**这条路还没试过**，是 [M0 第 11 样](../../history/rust-rewrite-m0-spikes.md)。

| 写回什么 | 写进哪个文件 | 怎么写 |
|---|---|---|
| 待办 | `todos.json` | 按旧格式整份写，旧文件里不认识的字段照留 |
| 每日笔记 | 同一个 `todos.json` | 今日笔记、归档里的笔记、笔记本三处 |
| 短语和剪贴板收藏 | `clipboard-history.db` | 拷一份升级前的数据库，只改短语和收藏。超过 32 MB 就不放进备份，改成导出文件，请用户在旧版里手动导入。`clipboard-images/` 不在名单上，所以升级以后新收藏的图片带不回去 |
| 网址收藏 | `clipboard-links.json` | 按旧格式整份写 |
| 别再自己升上来 | `settings.json` | 拿升级那天的旧文件，只改 `fuyu-update-preferences` 里两项：`skippedVersion` 写成刚退掉的版本，`autoUpdate` 写成 `off`。不写的话，旧版一打开又自己下载新版（核/system/update/prefs.rs:212） |

- **带回去的数据只有前四样。** 旧版只认写死的 14 个文件和 5 个文件夹（核/system/update_backup/store.rs:41、:58），多一个别的路径，整份备份作废（核/system/update_backup/store.rs:317）。倒数日存在 `plugins-v3/data/` 里，不在名单上，所以和其余的一样，停在升级那天。
- **平时就写，不等用户点「退回」。** 每天一次，每次退出时再写一次，连同待恢复的标记。新版打不开的人自己装回旧版，也能恢复，最多差一天。先写好新的一份，再删自己上一份；旧版自己做的那几份不碰。预览版平时不写：旧版正开着，写了标记，它下次启动真的会去恢复。用户想把在预览版里记的带回旧版，点一下「写回旧版」，那时才写一次，用的是同一套。
- **备份的样子**：`backups/pre-update-<版本>-<时间>/`，里面有 `manifest.json`（版本号 1，每个文件的大小和 SHA-256）、`local-storage.json` 和 `files/`。`local-storage.json` 不能少，写空的 `{}`，网页里的数据就不会被清（数据清单 17 第 15 条）。旧的 `settings-sync-meta.json` 也要带上，不然设置的改动时间会丢。文件放在 `files/` 下，但在 `manifest.json` 里要写进单独的 `settingsTimes` 一栏，**不能写进 `files` 列表**，写进去整份备份作废。
- **最后写 `backups/restore-pending.json`**，旧版靠它知道有东西要恢复。里面只写备份的名字。多写一个目标版本的话，版本对不上旧版就不恢复（核/system/update_backup/rollback.rs:87）。新版自己看到这个标记不理它。
- **点「退回旧版」时**，弹窗写清楚：哪四样带回去，其余停在哪天，自动更新会关掉。装在各家 AI 工具里的新钩子照还原单撤掉，换回旧的。

### 退回以后又升上来

用户在旧版里可能又改了东西，新版不能还拿着退回之前的那份。

1. 每次写备份时，记下旧文件的改动时间，和写回那几份的校验值。
2. 再升上来时对一遍。旧文件没变，或者还是恢复出来的那份，就接着用新版的数据。
3. 变过，就从旧文件重新搬一遍。原来那份新数据改名留着，问用户用哪份。**不合并。** 按插件分开看，一次问完。

### 预览版转正

预览版用自己的文件夹，在里面记的东西不在旧版那里。正式版第一次启动，发现这台电脑上有预览版的数据，就接着用预览版那份，连同它存的密码和还原单；旧版那份原样留着。导入以后两份都改过，就问用哪份，不合并。

### 五种装法和换代的先后

[目录结构](../layout.md)的「发版」一节有一张表，写 exe、MSI、便携版、商店版、Mac dmg 各怎么升、升级前谁备份、怎么退。和这里有关的四条：

- **exe 和 Mac dmg** 由旧版自己的更新器换上来，退回时也由新版下载旧版的安装包、验过签名再装。
- **MSI** 安装时写一个标记，新更新器照标记选包。认错了，会在旁边再装一份 exe 版。
- **便携版** 换包和退回都要用户自己动手，所以拷旧文件、写备份全靠新版主动做。
- **商店版** 浮屿里没有回退入口，出了事只能再交一个更高的版本号。最后交，等 exe 版全放开满 30 天。

**换代分三步**，哪一步出现丢数据或起不来，就停在那一步：

1. 先进旧版的测试版通道，满两周。
2. 正式版在官网接口按 5%、25%、100% 放，GitHub 上先发成 Pre-release。
3. 全放开以后，再设成 GitHub 的 latest。

换代前还要办下 SignPath 的签名。Windows 安装包到今天都没有代码签名，只有用户能申请。

### 最容易丢的几处

- **只在网页存储里有的那些。** 真读不出来，还有两份旧副本能救一部分：升级前备份里的 `local-storage.json`（后台自动装的那种不全，见[一页结论](#一页结论)第 7 条），和 `settings-before-kernel/local-storage.json`（只留了最早的一份，核/settings_file/original.rs）。
- **存着功能名的地方。** 收起条顺序、岛的页序、侧边翼、托盘卡片、快捷键、收起条手势（`command:<插件>:<命令>`）里写的都是旧 id。改名、合并过的不换，那一格就空了。
- **倒数日的按月、按周几重复。** 字段是 `repeatRule`（`1493e86c2` 加的）。不认它，重复就没了。
- **读不出当成没有。** 文件被占用、云盘没下完时，照数据清单 17 第 1 条等一等，不能记成「搬过了」。
- **已配对的手机。** 名单在 `devices.json`，钥匙在系统钥匙串，少一样就要全部重新配对，见 [AI 代理](agents.md)。
- **旧版装下的钩子。** 旧版没记怎么撤。搬家时要认出来、补一张还原单，不然卸载会漏。

## 进主程序的，逐个说

**plugin-kernel 插件内核**（kernel，L，第 1 批）
- 依据：服务表 基/host/services.mjs 399 行、订阅 基/host/service-interest.mjs 174 行；小样里整个内核原型 570 行。
- 名单文件坏了，按「还读得出的 → 上次记住的 → 默认」定（基/host/switch-recovery.mjs:48、:81），原样搬。JS 和 Rust 两边都有现成的测试，直接当验收。
- 定时由主程序代管，准点的用到点单。到点插件没接住，主程序自己弹。这是数据清单 17 第 45 条换了个做法。
- 「准点」由插件自己标。现在是一张写死 21 个名字的名单（基/host/timer.mjs:7）。
- 哪一块开始显示、不再显示，由它告诉插件。打开页面时刷新、页面开着才取数、审批卡有没有地方画，都靠这个。
- 装了哪些插件、开没开，照旧能同步到别的电脑，由它接 `sync.data/v1`，见[主程序自己的同步数据](#主程序自己的同步数据)。

**sandbox 插件进程**（sandbox，L，第 1 批）
- 依据：箱/plugin-base/src/supervisor.rs、箱/plugin-base/src/patience.rs。后者专门分清「电脑太忙」和「真卡住」：编译时的测试机上，半小时里宿主重启过 16 次（[记录](../../../investigations/performance/plugin-host-restarts.md)）。新版只数指令、不看钟，这个毛病就没了。
- **主进程自己崩了，由插件进程拉起来。** 画面、系统能力、到点单都在主进程里，它一没，岛和闹钟全停。插件进程发现管道断了，又没收到「正常退出」，就重新打开主程序，目标 5 秒内回来。10 分钟里第 2 次只开官方插件，第 3、4 次插件全停，第 5 次不再自己打开，先问用户。拉起以后它自己就退出，插件带着存好的状态重新起来；单实例保证只开一份。用户主动退出、装更新、系统关机都先发「正常退出」。
- **三样东西存盘，重开以后接着用**：到点单、没答的审批、剪贴板缓冲。密码管理器标了「别记」的不进缓冲，也就不存盘。
- 官方插件的进程一直在，哪怕一个插件都没开，为的就是有人看护。空的只占 0.4 MB。
- Windows 关机询问时先让插件存好，用户取消关机再起回来（壳/plugin_kernel/session_end.rs），这条留。
- 解释执行慢 3–8 倍：扫会话历史、解析大 JSON、算图都放在系统能力里。

**safe-mode 安全模式、出错停用、二分排查**（market、kernel，M，第 1 批）
- 依据：连着 2、3、4 次起不来逐级收紧，稳 60 秒清零（核/plugin_kernel/safe_mode.rs:10–18）。
- 单个插件：10 分钟出错 3 次就停用它，写明原因。旧版是一分钟 5 次（基/host/gate.mjs:13）。
- 级别要重排。原来最狠一级还剩内置功能，以后是「停第三方 → 官方退回上一版 → 只剩空岛和设置」。上一版在本机留着，不用下载。主进程自己连着崩也要算进来，10 分钟 3 次；现在只算插件宿主。
- 按住 Shift 启动、二分排查照搬。

**plugin-settings 插件的设置和小存储**（kernel，M，第 1 批）
- 依据：基/host/plugin-config.mjs、基/host/plugin-storage.mjs。「坏了、读不出就当空，下次写就盖掉」这个毛病 12-23 刚修好（`06b17e1bd`、`a01d7657e`）：现在会报错、拒绝写，用 `.bak` 恢复，坏文件另存一份（基/host/plugin-data-file.mjs:43–77）。
- 还缺两样，新版补上。`config.json` 只有声明了设置表单的插件才有备份（基/host/plugin-config.mjs:259），新版人人都有。写完没有落盘，断电可能丢（基/host/atomic-write.mjs:44–58）。
- 小存储一个插件 32 KB 的上限留着（基/host/plugin-storage.mjs:13）；大东西走 `fs` 或 `db`。
- 设置表单由主程序照清单画，插件没起来也能改。M1、M2 还没有设置窗口，外壳画一页「插件设置」，每个开着的插件一节，不占插件自己的 2 页。插件要跳过去用固定动作 `open_settings`；M3 搬进设置窗口，动作不变。
- 插件的设置和小存储能同步，由它接 `sync.data/v1`。

**settings-store 主程序自己的设置**（kernel，M，第 1 批）
- `fuyu-settings` 有 328 个字段（数据清单 2）。按名字粗分：202 个是岛和外观，留在主程序；126 个跟着插件走，光名字以 `agent` 开头的就有 68 个。
- 第 1 批只做新的设置文件。旧设置怎么对过来，归 [migrate](#从旧版搬数据migrate)，第 2 批。
- `autoTuckHoldTodo`、`autoTuckHoldAgent` 这类把功能名写进了岛的设置，改成「某个插件有事时别贴边」，由插件申请。

**commands 命令、快捷键、命令视图、按类型找命令**（kernel、`sdk/view`，L，第 1 批）
- 依据：基/host/commands.mjs。按键在 壳/plugin_kernel/keybindings.rs:102 触发，能先取选中的文字，也能限定只在某个程序里生效。这两样都留。
- 岛先弹开、内容后到：清单里写着这个命令要不要弹岛，不用问插件。现在是把 `search`、`ask` 两个名字写死在代码里（核/plugin_kernel/keybindings.rs:132）。
- `keybindings.json` 现在读不出当空，而且直接写。改成先写临时文件，读不出不当空；旧文件按 id 对照表搬。
- 命令视图就是一棵界面树，上限照[界面组件](../view-components.md)：500 个节点、256 KB。等 10 秒没交出来就算超时，照搬（基/command-views.mjs:10–19）。

**island-arbiter 岛面仲裁：谁能占收起条、弹横幅、变色**（shell，L，第 1 批）
- **只有一套仲裁。** 分几档、多久过期、几次算多、哪些不计次、怎么降级，正本都在[外壳「谁能占岛」](../shell-framework.md#三谁能占岛一套仲裁)，这里不重复。
- **插件弹横幅只有一条路**：往接入点 `island.banner/v2` 放一条，改字、撤掉、按钮点击都从这里走。`notices/v1` 只给本机接口和旧名字转接用，插件不直接调。
- 现在官方插件里只有番茄钟走它，内置的走另一条路（界/features/plugin-kernel/）。所以第 1 批就要做，还要拿 AI 会话的横幅压一遍。
- 核/outlet.rs、核/reminders.rs、核/notice_pause.rs（共 710 行）管「岛没开就走系统通知」，是同一件事的另一半，并进来了，行数已经算上。

**plugin-windows 插件的独立窗口**（shell，M，第 3 批）
- 依据：每个插件 8 扇、一共 24 扇、透明度不低于 0.15（基/host/windowsHelpers.mjs:8–10）；多屏换算在 核/plugin_kernel/plugin_windows/coords.rs，同目录 1,890 行测试能直接搬。
- 拖动、缩放、按形状穿透都要跟手，全归主程序，插件只收到最后的大小和位置。
- 更新插件时窗口不关，新的接着画（基/host/windows-carry.mjs），这条留。
- 名字叫 `plugin-window/v1`。`windows/v1` 已经是系统能力，管的是别的程序的窗口。

**桌面组件画布的布局**（算在[媒体和消息](media-messages.md)那条「桌面组件画布」里）
- 依据：核/plugin_kernel/desktop_widgets_owner.rs。一张布局表，记哪张卡在哪、多大、锁没锁、是谁放的；插件只能增删自己放的。
- 插件卸了，卡片留一块灰的占位，装回来还在原处。

**system-caps 系统能力的入口：截屏、键鼠、识字、声音、窗口、通知、跑程序**（system，XL，第 1 批）
- 第 1 批做[系统能力](../system-capabilities.md)里标了「第 1 批」的方法，M1、M2 各写哪些那里有名单；其余的跟着用它的插件走。
- 现在 16 个底层服务各有一层 JS 壳（界/features/plugin-kernel/host/，19 个文件 2,516 行），主要是查参数和查「谁在调、给没给权限」。参数交给类型，权限不查了，整层不要。Rust 那边的实现留着改名。
- 鼠标、截图、跑程序的输出怎么改，见[上一节](#主程序要新做的能力和为什么)。跑程序默认限时 60 秒、最长 30 分钟（基/app/process/run.mjs:3–4），照搬。
- 「把文件拖出去」是界面动作：界面树里标「这一项能拖出哪些文件」，不做成能力。GPUI 0.3.0 在 Mac 上能拖，Windows 上不能，用现有的系统代码补，见[外壳第六节](../shell-framework.md#六代码放哪gpui-缺什么)。
- 音效包和「完成、等你」这类事件名归 AI 会话的插件，这里只剩放一段声音。

**secrets 密钥**（system，S，第 1 批）
- 依据：每个插件 32 条、名字 64、值 8,192（核/plugin_kernel/secrets.rs:13–16），上限照旧。
- 插件默认只看得到自己的；读别人的要写明全名，不弹框，只防误读。
- Windows 一条实际只能放约 1,280 个字符，现在只有中转余额会自己分段（数据清单 10）。改成能力统一分段，旧的两种写法都要认。
- Mac 列不出钥匙串，名字清单 `plugin-secrets.json` 要一直留着，卸载靠它。
- **Mac 的「钥匙串」一行要留**：列出浮屿的条目、有几条要授权，点一下逐条弹框，弹之前先说这条是做什么的（壳/system/keychain_access.rs）。能力归 `secrets` 和 `os-permission`，画面在设置「通用」页。预览版读旧密钥时多半用得上。
- 插件的密钥能同步，由它接 `sync.data/v1`，只在用户开了加密同步时传。
- 读别人的密钥不拦，但记进[流水](#插件动过什么只看不拦)。

**biometrics 指纹、面容验证**（system，S，第 4 批）
- 依据：市场上的「2FA 验证码」（`@abramovathekla621/authenticator`）在用，12-23 的索引里只有它一个。
- 做成 `secrets` 的 `confirm_user`，不单立一个能力。照搬的规矩：一次只弹一个框，最长等 60 秒（壳/macos/biometrics.rs）。
- 旧版只有 Mac 有，Windows 回「这个系统没有」。新版一样，不加新的。
- 授权名单和审计记录不搬，没有权限了。

**network 联网：代理、系统证书、GitHub 加速**（system，L，第 1 批）
- 依据：核/system/proxy/（系统、手动、PAC、SOCKS）和 核/system/download_mirrors/ 已经是 Rust，直接搬。JS 里那份代理和证书处理不要，Rust 用的 `reqwest` 0.13 配上 `rustls` 能认系统证书。
- 普通请求、长连接、UDP、监听端口都由主程序代做。下载大文件直接落盘并核对校验值，插件只收进度。M1 只先做普通请求。

**plugin-install 从本机的文件装、换新、卸插件**（market，M，第 1 批）
- M1 就要能装、换新、卸，不然没有东西能把插件放进岛。先只认本机的 `.fuyu` 文件和文件夹，只有命令，没有页面。
- 依据：包的规则在 `plugin-manifest`，装的那段是市/marketInstall.mjs、市/marketOfflineBatch.mjs，都有测试。
- 包由主程序自己拆、自己核对，不走系统能力 `archive`：能装坏整个岛的东西，规矩要全在一处。
- **换新之前先拷一份它的数据文件夹。** 换到一半断电，要么是旧的，要么是新的。
- 从文件装只确认一次，照旧。

**market 逛市场和自动更新插件**（market，L，第 3 批）
- 这一批里最先做下载和验签，最晚 M4 末要能用。第一次启动、老用户升级、预览版都等它。
- 依据：市/ 里 23 个文件加 `plugin-market`、`plugin-manifest`，规则都有测试（数据清单 18）。从文件装那段已经在 `plugin-install` 里。
- 自动更新等 3 天、标了紧急的不等（`packages/plugin-market/src/select.mjs`:6、:11），第三方插件照旧。
- **官方插件的更新防的是自己人写坏。** 待办、剪贴板的修复都走这条，坏一个版本就是所有人一起坏：
  - 新版本先进这个插件的测试版，满 3 天再转正。这 3 天就是冷静期，不另外再等。
  - 修急事的能标紧急，不等。改了数据格式的版本不许标，上架时检查。
- 换仓库、换签名密钥照旧停下来等确认。
- **动作和推荐套装也归它。** 装、更新、撤销和插件走同一条路，依据市/marketActions.mjs、市/marketBundles.mjs。装好的动作怎么跑、怎么列出来，归 `actions` 插件。
- **单个插件能订阅测试版**，照旧（市/marketBeta.mjs）：只记在本机，只影响这一个插件，关掉就只看正式版。
- 插件被撤销时，照[流水](#插件动过什么只看不拦)给用户一张单子：它动过什么，建议换哪几把密码。

**first-install 第一次启动时把插件下齐**（market，M，第 3 批）
- 新做的，没有旧代码。下载和验签用 `market` 的，装用 `plugin-install` 那一段，不用一个个点确认。
- 管三件事：新用户装默认那套；老用户把原来开着的装回来；差哪几个记在本机，重启、断网以后接着装。
- 版本要配套：插件写明要哪一版契约，按主程序的版本挑能用的那版下，先装插件再打开那个功能。
- 验签不过的那个跳过，不影响别的，也不去别处找一份来装。
- 离线插件包也走这里：从文件装上以后，「还差几个」跟着减。

**plugin-manager 插件页：开关、详情、诊断、换谁当家**（market、shell，L，第 2 批）
- 逻辑在 market，页面在 `app/shell/settings`。5,959 行界面里已经不含授权页（1,860 行）和 Node 状态（351 行）。
- 留：开关、设置入口、谁在提供哪个服务、一键换回、每个插件的内存和用时。
- 新加：一键换回某个插件的上一版，连同那时的数据。
- 沙箱里每个插件的内存和指令数能直接数出来，不用像现在那样采样估算（基/host/memory.mjs）。
- 设置里写明现在由谁代答「允许」，能一键关。同一时间只认一个。

**app-updater 主程序自己的更新**（market，L，第 3 批）
- **先下好配套的插件，再换主程序。** 插件先放在一边，主程序换好、第一次启动时先换插件再开岛。没下全就不换主程序。
- 检查间隔、重试、静默安装的条件都在 核/system/update/ 里，纯规则，直接搬。
- 按安装格式选包：MSI 装的写了标记，照标记选；便携版只提示，商店版不查。
- 要新写的是 Tauri 插件替我们做的那几步：读清单、拉起安装器（`/P /R /UPDATE /ARGS`）、Mac 换应用包、没权限时弹管理员框。
- 「AI 会话在跑就不装」现在写死在更新里（壳/system/update_background.rs:84）。改成插件说一声「现在别重启」，更新不用认识任何一个插件。

**update-backup 升级前的备份、恢复、退回旧版**（market，L，第 2 批）
- 现在备份 14 个写死的文件和 5 个文件夹（核/system/update_backup/store.rs:41、:58），漏了 `plugins-v3/data/`。新版反过来：全带，插件自己标哪些是缓存。
- 现在单个文件超过 32 MB 就跳过，一次最多 256 MB（核/system/update_backup/store.rs:37–38），大的剪贴板库不在里面。大的按内容去重存。
- **单个插件的数据快照**：更新前拷的那一份，每个插件留最近 3 份，不满 14 天的也留着；同一个版本号反复装（开发时热换）只留 3 份。拷这一步第 1 批就在 `plugin-install` 里；整份快照、恢复、退回旧版是第 2 批。
- 退回旧版时写回什么、平时怎么写、又升上来听谁的，见[退回旧版](#退回旧版)。
- 旧版的安装包照旧从那一版自己的 `latest.json` 取，用同一把公钥验签；便携版只给下载地址。

**app-entry 启动、单实例、深链、双击文件、命令行参数**（shell，M，第 1 批）
- 启动顺序照搬：崩溃日志 → 助手进程 → 卸载清理 → 家目录和锁 → 配置包命令 → 单实例 → 恢复备份（壳/lib.rs:125–270）。恢复一定在插件起来之前。
- 网页链接第一次叫某个插件先问（`plugin-link-approvals.json`）；装插件、导入动作的链接都要点确认。
- 岛和卡片画不出来时，托盘菜单还要能退出、重启、关插件。

**shell-integration 系统右键、打开方式、拖文件进岛**（system、shell，M，第 3 批）
- 依据：核/shell_integration/ 已经是「想要什么、写过什么、照着清」三段（registry.rs、ledger.rs、plan.rs），没有业务词，几乎原样变成能力。
- 资源管理器一个文件起一个进程，等 450 毫秒并成一批（壳/shell_integration/mod.rs:28）。可执行类扩展名不许登记（核/shell_integration/plan.rs:10），留着。
- 几个插件都认这种文件时，岛上弹一条让用户挑，最多列 6 个（界/features/updater/shell-open/fileHandlers.ts:7），照搬。旧版停 20 秒（界/features/updater/shell-open/notices.ts:8）；新版算「要你处理」，停到选完或关掉。

**autostart 开机自启**（system，S，第 2 批）
- 依据：值名 `Fuyu`（核/system/startup.rs:15），整条命令最长 260 字符（核/system/startup_command.rs:10）；商店版走启动任务 `FuyuStartup`（核/system/msix.rs:23）。名字都不变。
- 用户在任务管理器里关掉的，不偷偷改回来，要写清楚（数据清单 17 第 36 条）。
- 现在靠起 `reg` 命令写注册表（核/system/startup.rs:21），改成直接调接口。

**home-dir 家目录、换位置、锁、文件权限**（kernel，M，第 1 批）
- 五个来源的顺序、便携版、`fuyu.lock`、换位置（核/home_dir/data_home.rs:130）照搬。换位置要弹选文件夹的窗，第 2 批随设置窗口做。
- 命令行找接口文件时不看指针文件，靠应用数据目录里那份副本（数据清单 11）。新命令行也读指针文件，但排在那份副本后面，所以副本每次都要写，新旧命令行都靠它。

**diagnostics 日志、崩溃记录、插件动过什么、复制诊断信息**（kernel，M，第 1 批）
- 依据：64 KB 的崩溃日志（核/home_dir/panic_log.rs:16），去掉密钥和用户名的规则（箱/fuyu-base/src/log_redact.rs、核/home_dir/diagnostics.rs），原样搬。
- 插件的日志是它发出的一种消息，主程序替它存，每个插件一份、有上限。
- 插件动过什么也归它记，见[下面](#插件动过什么只看不拦)。
- 启动计时只留环境变量 `FUYU_STARTUP_TRACE`（核/startup_trace/mod.rs:16）。

**profile 配置包 .fuyu-profile**（market，M，第 4 批）
- 依据：核/profile/format.rs:7–9，名字 `fuyu-profile`、版本 1、最大 1 MB。旧包里是旧设置键和内置功能名，导入时过一遍对照表。
- 读写那段归主程序：引导里、命令行 `fuyu profile` 里都要用，那时可能一个插件都没有。
- 密钥、路径、命令照旧不带（数据清单 17 第 26 条）。

**uninstall-cleanup 卸载清理**（market，M，第 3 批）
- 现在写死 66 个文件名加 13 个前缀（核/uninstall_cleanup.rs:7），数据清单里点出漏了 19 样，还有授权文件。以后数据都在各插件自己的文件夹里，按文件夹删，不用名单。
- 改过别的程序的（AI 钩子、MCP 配置），主程序照还原单撤，不用起插件。停用、卸载单个插件时撤的是同一张单。
- 旧版装下的钩子没有还原单。搬家时要认出自己的标记、补记一张，不然卸载会漏。
- 安装器会一直等它退出（装/ 1088 行），所以自己限时，超时记下来就走。Mac 和商店版卸载时跑不了自己的程序，在设置里给一个「清掉浮屿在别处留的东西」。

**cli 命令行里给 AI 用的部分：`mcp`、`activity`、`health`**（`sdk/cli`，S，第 3 批）
- 依据：箱/fuyu-cli/ 1,701 行，只依赖 `serde`，整个搬到 `sdk/cli`。它们只跟本机接口说话，所以跟着本机接口做。
- 同一个程序里还有 `fuyu plugin` 和 `fuyu relay`，那两样第 1 批就要，在总表里各有一行。包名叫 `fuyu-command`，免得和旧版重名；命令还是 `fuyu`，安装后的位置和工具名不变。
- AI 工具会一直开着旧的 `bin\fuyu.exe`，安装器是先改名再写新的（装/ 233–257、275 行）。所以升级后旧命令行还在跑，新版的 `/v1` 必须认得它。
- 插件给 AI 的工具名单是现问的（`/v1/mcp/tools`），命令行里不写死。
- 找 `local-api.json` 的顺序，每次调用都重新找（`src/fuyu/sdk/cli/src/local_api/find.rs`）：`--config`、`FUYU_NEXT_HOME`、程序自己在 `<家目录>/bin/` 里时的那个家目录、便携版的 `data`、应用数据目录、指针文件指的家目录、`FUYU_HOME`、`~/.fuyu`。前两个给了就用，后面的取第一个有这个文件的。
- 和旧命令行一样不一样，拿旧程序录下来的 63 条 MCP 消息和 61 次命令对着测（`src/fuyu/sdk/cli/tests/samples/`）。故意不同的只有这几处：
  - `FUYU_HOME` 旧的排最前，文件不在也用它。新版主程序不住在那里，照旧排最前的话，设了这个变量的人会一直读旧版留下的文件，令牌一换就再也连不上。哪天主程序改成拿 `FUYU_HOME` 当家目录，把它提回 `FUYU_NEXT_HOME` 后面。
  - 回复声称的长度大得离谱（2 的 63 次方字节起），旧的会崩溃，`fuyu mcp` 里那次调用一直等不到回答；新的回「Fuyu did not answer properly」。
  - 参数里有半个汉字这类不成文字的东西，两个都什么也不发、退出码 101。旧的打一段崩溃信息，新的说是哪个参数。
  - JSON 对象的第一个键叫 `$serde_json::private::RawValue` 时，新的会改掉它或拒收整条消息。这是 JSON 库自己用的名字，整个工作区都开着这个选项，单个包关不掉。没人会这么写，不修。
  - `fuyu --help` 多一行 `fuyu plugin`。

**onboarding 首次引导和「这版有什么新」**（shell，L，第 3 批）
- 界面 10,426 行里，装插件和离线导入约 1,700 行（按文件名估）。不用再等 Node，但插件要从市场下载，所以「装一个亮一个」的队列和从文件装都留。跳过引导的，自动下默认那套。
- 步骤照旧：打招呼、选形态、选套装、上手体验、完成（界/windows/onboarding/flow.ts:44）。「随时能关、选过的能撤销」也照搬。
- AI 会话、推送、邮箱那几步由插件给界面树。Mac 的系统授权（辅助功能、录屏）是系统要的，留。
- 「这版有什么新」跟主程序走；插件自己的更新说明在插件页看。

**dev-mode 开发版身份、热重载、开发日志、岛屿实验台**（kernel，M，第 1 批）
- 照 [GPUI 版方案「过渡期两个版本怎么共存」](../../history/gpui-shell-plan.md#过渡期两个版本怎么共存)：内部版用自己的标识、目录、端口，默认不碰钩子和开机自启；用户按家点了「接管」，才换那一家的钩子。
- 数据从正式版复制一份，核/dev_lane/data_copy.rs 有现成的「哪些不能带」名单。
- 正式版和开发版互相让快捷键的那套（壳/coexist/）缩成一条：两边都开着时，开发版不抢。
- 新加：每批消息录在本机，出了错能原样重放。插件只进消息、出消息，所以做得到。
- **岛屿实验台 `pnpm lab` 要留**：让开发版假装有刘海、在放歌、来消息、来审批（`docs/features/island-lab.md`）。没有它，外接屏和 Windows 上没法试刘海。正式版不开这个口子，照旧。
- **通知诊断要留**，只给开发和验收用：用一个独立的标识起一份，核对 QQ、微信的通知读不读得到（核/notification_diagnostics.rs，`scripts/build/verify-first-run-notifications.ps1`）。只有 Windows 有。

### 插件动过什么：只看不拦

不设权限，插件想做什么就做什么。主程序在本机记一份流水，**不拦、不弹框**，留 30 天。第 1 批做，归 `diagnostics`。

记四样：读了谁的密钥，起了什么程序，动了自己文件夹以外的哪些文件，连了哪些域名。

- 只记名字和次数，不记内容。密钥写名字，不写值；文件写路径。
- 只用在一处：插件被撤销时，照它给用户一张单子，写明建议换哪几把密码。
- 复制诊断信息时默认不带。

### 主程序自己的同步数据

四类数据的主人是主程序，不是哪个插件，所以由主程序接 `sync.data/v1` 交出去。哪些字段同步、哪些只留本机，照旧版的名单（核/sync/settings_whitelist.json）。

| 哪一类 | 旧版的键 | 谁交 |
|---|---|---|
| 装了哪些插件、开没开 | `fuyu-market-plugins` | kernel 的 `plugin-kernel` |
| 插件的设置和小存储 | 设置在同一个键里，小存储是 `fuyu-plugin-storage` | kernel 的 `plugin-settings` |
| 插件的密钥 | 类别 `pluginSecrets`，默认关，只在加密时传 | system 的 `secrets` |
| 外观预设 | `fuyu-setting-presets` | shell 的外观 |

**这四类不和旧版混在一起。** 旧版按类别读固定名字的文件（核/sync/layout.rs:13），28 个官方插件两版又是同一个 id：新版写进同一个文件，旧电脑会拿它整份换掉自己的小存储（市/storageMirror.mjs:88）。

- 和旧版共用的只有 `todos`（含每日笔记）、`snippets`、`links` 三类，格式照旧版，由数据插件交。
- 上面四类，加上动作、剪贴板收藏，都写进新版自己的文件，名字前面加 `v4-`。旧版不认识，就不会读。
- 所以一新一旧两台电脑，这几类先不通；都升上来就通了。

### 手机跟着换水母：`app-look/v1`

手机端问 `appearance.get`，电脑答现在是哪种水母画风（`src/mobile/src/ui/jelly/useDesktopJellySync.ts`）。旧版由主题市场的 `appearance/v1` 答；主题归了主程序，就由主程序的外观开一个只读服务 `app-look/v1`，`mobile-bridge` 用它。手机那头的名字和格式一个字不改。

## 做成插件的，逐个说

**local-api 本机接口**（插件，M，第 3 批）
- 等待办、每日笔记、剪贴板历史、AI 会话、审批都有了再做。
- 依据：核/local_api/ 和 壳/local_api/，自己不存用户数据，全是转手。规则 13 条见 [capture-ai-media.md](../capture-ai-media.md)「十四、本地接口」，验收测试现成。关了哪个插件，对应的路由照旧回 503。
- 难点是等：一个请求一个线程（核/local_api/server.rs:43–48），最多 32 个同时等（核/local_api/activities.rs:19），提问最长 600 秒（核/local_api/ask_store.rs:15）。沙箱里改成记编号，来了再答；插件重起时，没答的请求由主程序重送。
- 剪贴板改动、提问要在岛上问，走审批插件的 `approvals/v1`，不自己画。读剪贴板走 `clipboard-history/v1`。
- `local-api.json` 每次启动都写，端口、令牌、开关变了也写。家目录搬走了、或者是便携版时，应用数据目录里也要写一份一样的：命令行先看那里，用户开着的旧命令行也只认那里。没写成就告诉用户是哪个文件。
- 端口、令牌、开关的正本放插件自己的数据里。旧版写的 `local-api.json` 只在第一次接过来，以后只写不读：旧版每次启动都把自己的令牌和开关写进应用数据目录（核/local_api/mod.rs:95），新版的家目录就在那里。拿它当正本的话，用户退回旧版用一天再升上来，新令牌就没了，关掉的开关又开了。
- 令牌不能自己换（规则 2），脚本里写死了它。现在的 `http-server/v1` 每次启动都发新令牌（`Mounted.token`），要先让它能用插件给的令牌。
- 一键写三家 MCP 配置也归它（核/agent_status/mcp_config.rs 和外壳那份，343 行，已经算上）。改配置、保住注释用 `sdk/libs` 里的库，写的时候带上怎么撤。

**about 关于：贡献者和交流群**（插件，S，第 4 批）
- 依据：界/features/updater/contributors/、界/features/updater/community/。6,014 行里大半是同一份名单的四种排法。新版在设置里留一份简单名单加链接，贡献者墙放官网。
- 群二维码照旧从官网和 GitHub 取（界/features/updater/community/communityGroups.ts:1–3），地址不变，换图不用发版。
- 版本号、更新、更新日志留在主程序的更新页。

## 不要的，和去掉前要看的

**node-host**（2,644 / 7,712 / 351）
- 依据：固定下 Node 26.13.1（箱/plugin-base/src/runtime.rs:11）；主宿主、受限宿主、线程池、独立进程四种跑法，再一层层堵 Node 的接口。沙箱天生分开，都用不上。
- **去掉前先换掉 Antigravity 的审批钩子。** 它是一段 JS，用浮屿的 Node 跑，去掉后会悄悄失效。换成 `fuyu` 命令，见 [AI 代理](agents.md)。

**webview**（1,699 / 3,795 / 1,935）
- 没有网页，内存、恢复、插槽加载这些都没有对象了。
- **界面字号不跟 Windows 的「文本大小」走**，和旧版一样。旧版专门把系统的放大抵消掉，不然内容会被裁（壳/webview_scale.rs、`6d516f464`、`681ddad50`）。GPUI 会不会自己跟着放大没试过，会的话 kit 也要抵消。
- 只留一样：画面出问题时的 `--software-rendering`（壳/webview_gpu.rs:106），GPUI 下怎么接没测。

**permission-grants**（1,584 / 761 / 1,860）
- 不设权限，`*-plugin-grants.json` 和 `access.json` 都不读、不搬。
- 两份看着像授权、其实不是的要搬：`notification-plugin-mutes.json` 是用户点过的静音（核/plugin_kernel/notifications.rs:9），`plugin-link-approvals.json` 防的是网页（核/plugin_kernel/plugin_link.rs:6）。手机那两份跟手机远控走。

**old-migrations**（2,427 / 1,553 / 973）
- 新版只认 0.4.x 留下的数据。改名、第 2 版插件、内置转市场这三套搬家都不带。
- 改名兼容原定 2027-05 或 0.5.0 之后删，哪个晚按哪个（`docs/architecture/contracts/renames.md`:14）。旧版照这个日子删；新版从一开始就不带，换代要是早于 2027-05，就比原定的早。

**plugin-accounts**（390 / 126 / 0）
- 依据：在 `plugins/v3/` 和 12-23 的市场索引里都搜过 `accounts/v1`，没有一个插件用。
- 网页登录变成开发包里一段现成代码，用 `http-server.wait_once`、`net`、`secrets` 拼出来。

**macos-widgets**（1,702 / 376 / 0），另有 1,170 行 Swift
- 还是原型，默认不进发版（[原型记录](../../plugins/macos-widgetkit-prototype.md)第二节），用户手里没有。
- 只有天气声明了它，去掉不影响别的。要写 Swift，和「完全用 Rust」不合。

**plugin-try**（168 / 118 / 216）
- 靠网页窗口跑作者另交的试用网页（壳/plugin_try_window/mod.rs:15），没有网页就跑不了。
- 新插件装上就能用，不喜欢再卸，数据也能一起删，用不着先试。

**team-market-sources**（0 / 579 / 267）
- 依据：最多加 8 个私有源，各用各的密钥（市/marketSourceConfig.mjs:6）。没有看到有人在用的记录。
- 第一版不做，新索引的格式留好位置；从文件装还在。

**error-reports**（0 / 173 / 81）
- 依据：默认关，接收地址要用户自己填（市/errorReports.mjs:33），我们没有接收的服务器。
- 插件详情里已经能复制报错（界/windows/settings/PluginDetailTabs.tsx:137），发给作者够用；复制前先去掉用户名和路径。

## 不带过去的旧行为

| 哪里 | 不带什么 | 为什么 |
|---|---|---|
| plugin-kernel | 35 条内置清单；写死 21 个插件名的「不许放慢」名单；八种启动条件（基/host/activation.mjs） | 没有内置了；来了消息就起 |
| settings-store | `settings.json` 和网页存储互相当镜像的那一套。`newerValues` 只在搬家时读一次 | 没有网页，就没有两份正本 |
| island-arbiter | 内置和插件各走一条路；最高的 `privacy` 档 | 只有一套仲裁 |
| plugin-windows | 窗口凭证、每扇窗单独验身份 | 防的是网页 |
| 桌面组件画布 | 放卡片、读图片文件夹要逐项授权 | 没有权限 |
| network | Mac 上系统代理变了，插件宿主不知道 | 请求都由主程序发，毛病自己没了 |
| market | 「多要了能力就先停」；手动装的插件跑在受限进程、很多服务用不了 | 没有权限 |
| app-updater | 贡献者、交流群、试用挂在更新的目录里 | 和更新没关系 |
| autostart | 认旧值 `FocuSD Island` | 只认 0.4.x |
| diagnostics | 设置里的启动计时开关、网页错误日志、事件频率统计 | 没有网页 |
| uninstall-cleanup | 按写死的文件名单删 | 按插件文件夹删 |
| onboarding | 等 Node、下 Node 的那几步 | 没有 Node |
| dev-mode | 正式版给开发版让快捷键的开关 | 开发版一律不抢 |
| local-api | 岛 5 秒没答就回 504 的那条转发 | 没有网页要转了 |
| about | 名单的另外三种排法；单独的插件系统状态页（界/windows/settings/AboutPluginSystem.tsx） | 数字并进插件页 |

## 行为清单里要划掉或改写的

这几条「必须保住」和「没有权限」冲突，验收时照这里的办：

| 条目 | 怎么改 |
|---|---|
| 数据清单 17 第 30 条后半句：插件要开网络共享上的程序，直接拒绝（`4703834c2`） | 划掉。前半句「用户从快捷启动打开，先问一次」留着 |
| 数据清单 17 第 59 条后半句：市场的写操作只收设置窗口发来的（`8693850e5`） | 划掉。「卸载先核对 id」留着；网页链接来的照旧要点确认 |
| 数据清单 13：多要能力时停自动更新；手动装的在受限进程里跑 | 划掉。换仓库、换签名密钥照旧停 |
| 数据清单 4.4：授权文件坏了就撤回授权、再问用户 | 只有手机那两份、静音、链接这四样还适用。`plugin-secrets.json` 是名字清单，不是授权，照留 |
| [capture-ai-media.md](../capture-ai-media.md) 里 `ocr/v1`、`capture/v1` 的权限和受限插件规则 | 划掉。图片大小、像素和超时的上限留着 |

## 没核实的

- 官方插件 `.wasm` 包的真实大小；七十来个插件同时起来要多久。
- Windows 上读 LevelDB 用哪个库；旧版还开着时能不能读。
- GPUI 在远程桌面、没有独立显卡时画不画得出来，是 [M0 第 4 样](../../history/rust-rewrite-m0-spikes.md)。
- 主进程崩了由插件进程拉起来，只写在纸上，没试过。
- 国内网络下，第一次启动把插件下齐要多久、多少人会下不全。
- 商店版第一次启动就下载这么多插件，商店审核有没有意见，没查。
- 退回旧版时写的那份备份，旧版会不会照着恢复，没试过。32 MB 那条是旧版**做**备份时的上限；恢复时的代码里没看到查大小，大库也许能直接放进去，要试。
- 旧版恢复以后会不会真的不再自己升上来。看代码是设置文件说了算（界/lib/settings-backup/settingsFile.ts:41），没跑过，M0 退回以后开着旧版 30 分钟看。
- 旧版恢复待办以后会不会马上又整份写一遍。会的话，没改过也会被当成改过，要多问用户一次。
- MSI 装回低版本拦不拦，没试。
- 插件进程直接提供 `std::fs`、时间、随机数、`println!` 只是建议，编译目标先按 `wasm32-wasip1` 试，是 [M0 第 8 样](../../history/rust-rewrite-m0-spikes.md)。
- `reqwest` 认系统证书是照依赖的写法判断的，没在装了公司证书的机器上试。

## 附：每个功能的接口表

写契约和建插件文件夹时照这张表开头，之后以代码为准。

| 名字 | 批 | 验收对着 | 系统能力 | 提供 | 用到 | 放在哪 | 界面组件 |
|---|---|---|---|---|---|---|---|
| 插件内核<br>`plugin-kernel` | 1 | data-and-contracts.md「4.5 插件平台 plugins-v3/」；「17 必须保住的规则」第 6、45 条 | `fs`、`timer` | `plugins/v1` | `sync.data/v1` | `settings` | `list`、`toggle`、`text` |
| 插件进程<br>`sandbox` | 1 | data-and-contracts.md「17 必须保住的规则」第 45 条 | `timer` | — | — | — | — |
| 安全模式、出错停用、二分排查<br>`safe-mode` | 1 | data-and-contracts.md「4.5 插件平台 plugins-v3/」（safe-mode.json、bisect.json）；「17 必须保住的规则」第 6 条 | `fs`、`notify` | — | — | `settings`、`tray`、`banner` | `list`、`button`、`toast` |
| 插件的设置和小存储<br>`plugin-settings` | 1 | data-and-contracts.md「4.5 插件平台 plugins-v3/」（config.json、storage.json）；「17 必须保住的规则」第 1、7、46 条 | `fs`、`secrets` | `settings/v1`、`storage/v1` | `sync.data/v1` | `settings` | `form`、`input`、`toggle`、`select`、`slider`、`list` |
| 主程序自己的设置<br>`settings-store` | 1 | data-and-contracts.md「2 settings.json」；shell.md「0. 设置怎么存（各节共用）」 | `fs` | `app-settings/v1` | — | `settings` | `form`、`button`、`toast` |
| 命令、快捷键、命令视图、按类型找命令<br>`commands` | 1 | data-and-contracts.md「4.5 插件平台 plugins-v3/」（keybindings.json）；shell.md「6. 设置窗口」录快捷键那条 | `hotkey`、`selection`、`windows` | `commands/v1` | — | `settings` | `list`、`input`、`form`、`popover` |
| 岛面仲裁<br>`island-arbiter` | 1 | shell.md「1. 岛本身：开合、焦点、层级」「1b. 岛本身：尺寸、页面、收起条」；agents-and-messages.md「提醒（公共队列、休息提醒、健康提醒）」和消息横幅各节；productivity.md「0. 几项共用的规则」 | `timer`、`notify` | `island/v1`、`activities/v1`、`notices/v1` | — | `banner`、`trail`、`tray`、`settings` | `text`、`icon`、`button`、`progress` |
| 插件的独立窗口<br>`plugin-windows` | 3 | shell.md「2. 窗口」（插件窗口那几条）；data-and-contracts.md「4.5 插件平台 plugins-v3/」（window-rules.json） | — | `plugin-window/v1` | — | `window`、`settings` | `toggle`、`slider` |
| 系统能力的入口<br>`system-caps` | 1 | capture-ai-media.md「一、截图」「四、识字（OCR）」「十一、系统状态」；shell.md「4. 贴边和全屏」；productivity.md「5. 剪贴板」（监听、贴回、Win+V 那几条） | `screen`、`input`、`ocr`、`selection`、`audio`、`sysinfo`、`power`、`windows`、`accessibility`、`notify`、`process`、`clipboard`、`image` | — | — | — | — |
| 密钥<br>`secrets` | 1 | data-and-contracts.md「10 凭据」；「17 必须保住的规则」第 25、26 条 | `secrets`、`os-permission` | `secrets/v1` | `sync.data/v1` | `settings` | `input`、`list`、`button` |
| 指纹、面容验证<br>`biometrics` | 4 | 没有行为清单，开工前补；依据是 docs/architecture/platforms.md「插件生物识别验证」那行 | `secrets` | — | — | — | — |
| 联网<br>`network` | 1 | capture-ai-media.md「七、快问和 AI 服务」代理那几条；data-and-contracts.md「4.2 用户配的连接和选择」（network-proxy.json、github-mirrors.json） | `net` | `net/v1` | — | `settings` | `form`、`select`、`input`、`button` |
| 装、换新、卸插件<br>`plugin-install` | 1 | data-and-contracts.md「13 插件包和市场」（从文件装那条）；「17 必须保住的规则」第 59 条 | `fs`、`crypto` | — | — | — | — |
| 逛市场和自动更新插件<br>`market` | 3 | data-and-contracts.md「13 插件包和市场」；「17 必须保住的规则」第 43、44 条 | `net`、`fs`、`crypto` | `market/v1` | — | `settings` | `list`、`grid`、`image`、`markdown`、`button`、`progress`、`tabs`、`input` |
| 第一次启动时把插件下齐<br>`first-install` | 3 | shell.md「7. 首次引导」（断网那条）；data-and-contracts.md「13 插件包和市场」（从文件装） | `net`、`fs`、`crypto` | — | — | — | `progress`、`list`、`button` |
| 插件页<br>`plugin-manager` | 2 | data-and-contracts.md「4.5 插件平台 plugins-v3/」；shell.md「6. 设置窗口」 | — | — | — | `settings` | `list`、`toggle`、`button`、`tabs`、`metric`、`chart`、`markdown`、`popover` |
| 主程序自己的更新<br>`app-updater` | 3 | data-and-contracts.md「8 更新」；「17 必须保住的规则」第 35–37、39–42 条 | `net`、`fs`、`crypto`、`notify`、`sysinfo`、`power` | — | — | `settings`、`tray`、`banner` | `button`、`progress`、`markdown`、`toggle`、`select`、`list` |
| 升级前的备份、恢复、退回旧版<br>`update-backup` | 2 | data-and-contracts.md「6 备份和回退」；「17 必须保住的规则」第 12–20、53 条；productivity.md「11. 备份恢复」 | `fs`、`crypto`、`db` | `backup/v1` | — | `settings` | `list`、`button`、`progress` |
| 从旧版搬数据<br>`migrate` | 2 | data-and-contracts.md「2 settings.json」「3 localStorage」「4 家目录里的文件」「5 应用数据目录和别处」「6 备份和回退」「10 凭据」「14 导入导出格式」；「17 必须保住的规则」第 1、12–20 条 | `fs`、`db`、`secrets` | — | — | — | `list`、`button`、`progress` |
| 启动、单实例、深链、双击文件、命令行参数<br>`app-entry` | 1 | data-and-contracts.md「11 启动、单实例、深链、命令行」 | `shell-integration` | `links/v1` | — | — | `button`、`toast` |
| 系统右键、打开方式、拖文件进岛<br>`shell-integration` | 3 | data-and-contracts.md「9 注册表、开机自启、文件关联」；「17 必须保住的规则」第 38 条 | `shell-integration`、`fs` | — | — | `command`、`settings`、`banner` | `list`、`button`、`toggle` |
| 开机自启<br>`autostart` | 2 | data-and-contracts.md「9 注册表、开机自启、文件关联」；「17 必须保住的规则」第 35、36 条 | `shell-integration` | — | — | `settings` | `toggle`、`text` |
| 家目录、换位置、锁、文件权限<br>`home-dir` | 1 | data-and-contracts.md「1 家目录在哪」；「17 必须保住的规则」第 1、7、27 条 | `fs`、`dialog` | — | — | `settings` | `input`、`button`、`progress` |
| 日志、崩溃记录、插件动过什么、复制诊断信息<br>`diagnostics` | 1 | data-and-contracts.md「4.6 台账、日志和缓存」；「17 必须保住的规则」第 29 条 | `fs`、`clipboard` | — | — | `settings` | `list`、`text`、`button`、`code` |
| 配置包 .fuyu-profile<br>`profile` | 4 | data-and-contracts.md「14 导入导出格式」「11 启动、单实例、深链、命令行」；productivity.md「11. 备份恢复」 | `fs` | `profile/v1` | — | `settings` | `list`、`button`、`toast` |
| 卸载清理<br>`uninstall-cleanup` | 3 | data-and-contracts.md「15 卸载」；「10 凭据」 | `fs`、`secrets`、`shell-integration` | — | — | — | — |
| 命令行里给 AI 用的部分<br>`cli` | 3 | data-and-contracts.md「11 启动、单实例、深链、命令行」「12 本地接口、审批、MCP、钩子」；capture-ai-media.md「十四、本地接口」 | — | — | `local-api/v1` | — | — |
| 首次引导和「这版有什么新」<br>`onboarding` | 3 | shell.md「7. 首次引导」 | `os-permission`、`windows`、`sysinfo` | — | — | `window`、`onboarding.step` | `button`、`image`、`grid`、`progress`、`text`、`form` |
| 开发版身份、热重载、开发日志、岛屿实验台<br>`dev-mode` | 1 | data-and-contracts.md「1 家目录在哪」（开发版那条）；「17 必须保住的规则」第 4、34 条 | `fs`、`timer` | — | — | `settings` | `text`、`list`、`button` |
| 本机接口<br>`local-api` | 3 | capture-ai-media.md「十四、本地接口」；data-and-contracts.md「12 本地接口、审批、MCP、钩子」 | `http-server`、`fs`、`crypto`、`timer`、`clipboard` | `local-api/v1`、`ai.tools/v1` | `todos/v1`、`notes/v1`、`clipboard-history/v1`、`agents/v1`、`approvals/v1`、`activities/v1`、`notices/v1` | `settings` | `toggle`、`text`、`button`、`list`、`code` |
| 关于<br>`about` | 4 | shell.md「6. 设置窗口」（关于页） | `net`、`image` | — | — | `settings` | `grid`、`image`、`list` |
