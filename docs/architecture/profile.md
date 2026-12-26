# 配置包 `.fuyu-profile` 的格式与实现计划

> E119.16（#1920），2026-12-11 起。调研见 [plugin-developer-gap-analysis.md](../research/plugin/plugin-developer-gap-analysis.md) 5.5 节，用户 2026-12-10 定：配置包的入口首次引导和命令行都做。用法见 [features/new-computer-profile.md](../features/new-computer-profile.md)。

## 要解决什么

新电脑装好浮屿后 3 分钟配齐整机工作流。之前只有两样东西：

- 设置 → 通用里的**整份设置备份**（`lib/settings-backup/`）：`BACKUP_KEYS` 的 localStorage 原文，字符串套字符串，没法 diff，也带着屏幕尺寸、本机路径这类换了电脑就不对的值。
- **跨设备同步**（`sync/`）：要两台电脑都在、配好 WebDAV 或局域网，插件不会自己装上。

配置包是第三样：一个能放进 Git、能 diff、能经 winget / Homebrew 一键用上的 JSON 文件，只带「怎么用浮屿」，不带「这台电脑是什么样」。

## 格式（`version: 1`）

```json
{
  "format": "fuyu-profile",
  "version": 1,
  "exportedAt": "2026-12-11T08:00:00Z",
  "from": { "app": "0.3.20", "platform": "macos" },
  "plugins": [
    { "id": "@fuyu/weather", "version": "^1.4.0", "source": "market", "enabled": true, "config": { "city": "上海" } },
    { "id": "@ann/hand", "source": "manual", "enabled": true }
  ],
  "builtins": {
    "todos": { "enabled": true },
    "messages": { "enabled": true, "config": { "mail": false, "qq": true, "wechat": true } }
  },
  "settings": {
    "fuyu-settings": { "appearanceMode": "dark", "fontScale": 1.1 },
    "fuyu-island-pages": { "version": 1, "order": ["fuyu", "todo"], "hidden": [] },
    "fuyu-locale": "zh-CN"
  },
  "shortcuts": { "plugins": { "@fuyu/weather": { "refresh": "Ctrl+Alt+W" } } },
  "machineSpecific": ["fuyu-save-directory", "fuyu-settings.islandMonitor"]
}
```

| 字段 | 内容 |
|---|---|
| `format`、`version` | 固定 `"fuyu-profile"`；`version` 比程序认识的大时整份拒绝（`profile.newerVersion`），不猜 |
| `exportedAt`、`from` | 导出时间（UTC）、导出它的浮屿版本和平台（`windows` / `macos`）；`from.platform` 和本机不同时，应用时跳过快捷键（Ctrl 和 ⌘ 对不上） |
| `plugins` | 市场插件，按 `id` 排序。`version` 是导出时装的版本写成 `^x.y.z`，只用来提示（市场只装最新版，最新版的主版本超出范围时预览里标出来）；`source: "manual"`（从文件装的）只有名字和开关，应用时只提示「要自己装」；`config` 是插件 `config.json` 的内容，规则和同步的插件名单一样（`sync/categories/plugin_roster.rs` 的 `syncable`）：去掉名字像密钥的字段，路径、命令、程序位置留在本机、只在 `configLocal` 里记下键名（见下面「插件设置里哪些跟着走」），超过 16 KB 不带、改写 `configOmitted: "tooLarge"`。`storage` 留给 `ctx.storage` 快照（E119.17 定接口后才写，现在导出不写、应用时跳过并在预览里说） |
| `builtins` | 每个内置插件的开关（`enabled`），以及 `plugins.yml` 里写过的 `config`（标量值）；必需的内置插件（`kind: essential`）不写。程序路径、启动开关、代理、地址端口和本机接口授权类的键（`profile/rules.rs` 的 `is_local_only_builtin_key`：按插件列的几项，加上名字里带 path、command、proxy、url、host、port 等词的）导出和读入时都去掉，只能在本机设置里改（D256） |
| `settings` | `BACKUP_KEYS` 里的设置，排除下面「机器相关的项」和插件名单 `fuyu-market-plugins`（已在 `plugins`）。值是对象或数组的写成解开的 JSON，方便 diff；其余（`"zh-CN"`、`"true"`）照 localStorage 原文写字符串，应用时原样写回 |
| `shortcuts.plugins` | `plugins-v3/keybindings.json` 里改过的插件命令快捷键（`{ 插件 id: { 命令 id: 按键 } }`）。浮屿自带功能的快捷键在 `settings` 里各自的字段 |
| `machineSpecific` | 导出时因为属于这台电脑而没带的项，`键`、`键.字段`、`builtins.<插件>.<键>` 或 `plugins.<插件 id>.<键>`，只给人看，应用时不读 |
| `signature` | 预留：`{ "alg": "ed25519", "publicKey", "value" }`，签的是去掉 `signature` 后按键排序的 JSON。v1 不产生签名；应用时有这个字段也只显示「签名还不能核对」，不当作已验证 |

写出来的文件键按字母排序、两格缩进、结尾换行，同样的状态导出两次只有 `exportedAt` 不同。最大 1 MB（`profile.tooLarge`）。

### 机器相关的项（不导出）

规则在 `src/desktop/tauri/crates/fuyu-kernel/src/profile/rules.rs`，导出时去掉，读入时也再去一遍（防手改的文件把它们带进来）：

- 整个键：`fuyu-save-directory`（本机路径）、`fuyu-desktop-widgets`（摆在哪块屏幕的哪里）、`fuyu-qq-mail-settings`（邮箱账号）、`fuyu-update-preferences`、`fuyu-update-channel`、`fuyu-daily-widgets`（个人日常记录）、`fuyu-market-plugins`（走 `plugins`）。
- 字段：`fuyu-settings` 的 `islandMonitor`、`customFontId`（字体文件在本机）、`lyricsFolder`、`topEdgeLayoutVersion`、`agentHooksAutoInstall`、`agentHooksAutoUpdate`；`fuyu-screenshot-settings` 的 `saveFolder`、`version`；`fuyu-agent-push` 的 `server`、`mutedHosts`、`ccConnect`。
- 名字像密钥的字段（`password`、`passwd`、`token`、`secret`、`authcode`、`apikey`、`credential`，不分大小写，忽略 `-` `_`，嵌套的也去），和同步用的是同一个函数。密钥本身在系统凭据里，从来不读。

### 插件设置里哪些跟着走（D270）

配置包和同步的插件名单用同一套判断，Rust 在 `sync/categories/config_keys.rs`，宿主和窗口在 `src/desktop/ui/utils/pluginConfigKeys.mjs`，两边用同一份用例 `tests/fixtures/plugin-config-keys.json` 对照。

| 类别 | 怎么认 | 怎么处理 |
|---|---|---|
| 只属于这台电脑 | 键名里有 path、dir、folder、command、cmd、exe、program、binary、args、script 等词，或以 file 结尾；值是绝对路径（`C:\`、`\\`、`~/`、`/Users/` 等）；插件在设置表单里写了 `localOnly: true`，或 `format` 是 `file` / `folder`。开关和数字不算 | 导出、读入、同步都不带，键名记进 `configLocal`。导入预览里列在「这些要在这台电脑上重新设置」，本机已经填过的不列 |
| 服务器地址 | 键名里有 url、uri、endpoint、host、server、proxy、port 等词，或值是带协议的网址、像域名 | 跟着走，导入预览里逐条列出 |
| 其余 | 判断不出类别 | 照常跟着走 |

- 嵌套对象里只留下那一个字段；列表里只要有一项带路径或命令，整个列表留在本机。
- 换上别处来的设置时，本机的路径、命令和名字像密钥的字段不会被盖掉或清掉。
- **地址和密钥**：本机存着这个插件的密钥（`secrets/v1` 里有，或它的 `config.json` 里有名字像密钥的字段；查不到时按有算），而包里的地址和现在的不一样时，先保留本机地址；用户在预览里勾上才换，否则已有的密钥会发往新地址。同步名单走同一条规则：插件页的横幅把两边地址都写出来，「用那边的设置」不动地址，另有「地址也一起换」。加密或证书校验从开变关走同一条规则，按钮是「这些也一起换」。
- 带密钥的列表按每一项的身份和地址配对；认不出、有重复，或那边少了带密钥的项时，整段保留本机，并列进「这些要在这台电脑上重新设置」。完整规则见 [contracts/data-sync.md](contracts/data-sync.md) 的「别处来的插件设置怎么合进本机」。
- 清单里的声明只有装过这个插件的电脑读得到。旧版浮屿导出的包里带着声明过 `localOnly` 的键、而这台电脑没装过这个插件时，只能按键名和值判断。

和同步白名单的「`local`」不是一回事：同步里屏幕尺寸、快捷键是 `local`，因为两台电脑同时在用、各有各的屏幕；配置包是把一台电脑的用法搬到新电脑，这些照搬是想要的。

## 导出

`src/desktop/tauri/crates/fuyu-kernel/src/profile/export.rs` 只读家目录里的文件，不用开岛、不用 WebView：

| 来源 | 填哪里 |
|---|---|
| `settings.json`（主窗口按 `BACKUP_KEYS` 写的镜像，D30.2） | `settings`；其中 `fuyu-market-plugins` 给 `plugins` 的 `id`、`source`、`enabled`、`config` |
| `plugins-v3/packages/<id>/package.json` | `plugins[].version` |
| `plugins-v3/plugins.yml` 加程序自带的 `builtins.json` | `builtins` |
| `plugins-v3/keybindings.json` | `shortcuts.plugins` |

`settings.json` 读不到或格式不对时报 `profile.noSettings`（命令行退出码 3），不导出半份。

## 应用

先列出、等确认，再动手。顺序：

1. **读入**（Rust `profile::format::parse`）：校验 `format`、`version`、大小，去掉机器相关的项和像密钥的字段，交给设置窗口。
2. **预览**（`lib/profile/plan.ts`，纯函数）：和本机现状比，分成「要装的插件」「要市场页逐个确认的插件」（未审核、作者密钥变了、带警告）、「装不了的」（市场里没有、手动装的）、「要改的开关和插件设置」、「要改的设置」（按键列出改了几项）、「插件会连的服务器地址」和「要重新设置的」（D270）、「跳过的」（跨平台的快捷键、`storage`、签名）。和本机一样的项不列。
3. **确认后应用**（设置窗口）：设置按字段合进本机的值（对象逐字段覆盖，本机有而包里没有的字段留着，所以机器相关的字段不会被清掉），经 `restoreBackup` 写回并通知各窗口；内置插件开关经 `builtinSwitches` 的桥接；插件按同步名单的那套装（`installRosterItem`：先写设置、再 `installMarket`、按 `enabled` 设开关），已装的改设置走 `applyRosterConfig`；插件快捷键经 `commands/v1.setKeybinding`。

应用不删东西：包里没有的插件、设置不卸载、不重置。

## 命令行

主程序（Windows `fuyu.exe`，Mac `Fuyu.app/Contents/MacOS/fuyu`）认三条子命令，解析在 `profile/cli.rs`，在 `run()` 里 `home_dir::init` 之后、建 Tauri 之前处理：

| 命令 | 做什么 |
|---|---|
| `fuyu profile export <file> [--force]` | 不启动岛，直接从家目录导出；`<file>` 已存在时要 `--force` |
| `fuyu profile apply <file\|https-url>` | 文件先在本进程读入校验（坏文件当场报错退出），网址只校验形式；通过后照常启动：岛已在运行就由单实例把参数转给它，没在运行就自己成为岛。岛打开设置窗口显示预览，等用户确认 |
| `fuyu plugins install <@scope/name>` | 校验包名后同上转给岛，走 `fuyu://market/install/…` 的那条路（市场的安装确认框） |

- 退出码：`0` 成功（`apply` 和 `plugins install` 是「已交给浮屿」，不是「已经装好」），`1` 意外错误，`2` 用法不对，`3` 输入不对（文件读不了、不是配置包、版本太新、太大、包名或网址不对），`4` 写文件失败。
- 输出：成功信息写标准输出，错误写标准错误，英文。Windows 的 `fuyu.exe` 是窗口程序，先 `AttachConsole(ATTACH_PARENT_PROCESS)` 接上调用它的终端（`win32/parent_console.rs`）；被重定向时照常写进重定向的文件。
- 单实例：转发靠 `tauri-plugin-single-instance`（Windows 命名管道、Mac 套接字）。第二个进程在转发后以 0 退出，所以 `apply` 的退出码只说明「文件没问题、已交出去」。
- 网址：只认 `https://`，≤ 2048 字符；岛里用 reqwest 下载（20 秒超时，最多 1 MB），下载失败在设置窗口里报，不在命令行。
- 冷启动和转发时都不把文件路径交给前端：Rust 读好原文、存进待处理（`take_pending_profile`），设置窗口取走。

## 界面

- 首次引导最后一步「你从哪来」加「导入配置包」：选文件（`.fuyu-profile`、`.json`）后结束引导，打开设置窗口显示预览。
- 设置 → 通用 → 备份与恢复，加「导出配置包」「导入配置包」两行；导出写到下载文件夹（`fuyu-<日期>.fuyu-profile`，重名加序号），显示路径和「在文件夹中显示」。
- 预览是设置窗口里的弹窗，命令行、引导、设置三个入口共用。

## 离线配置包（`--offline`，留给 P2 的 M8）

只写方案，不实现。`fuyu profile export <file> --offline` 打成一个 zip（后缀 `.fuyu-profile.zip`）：

- 根上 `profile.fuyu-profile`（同上），`packages/<id>/<version>.fuyu`（市场下载来的原包，带市场签名，安装时照常验签和 SHA-256），`runtime/node-<平台>-<架构>.tar.gz` 加 `SHA256SUMS`（[offline-bundle.md](plugins/offline-bundle.md) 第二步要的 Node）。
- 应用时先用包里的插件和 Node，市场能连上时再比对版本。插件包的签名链不变，离线包本身不签名（签名随 `signature` 字段一起做）。
- 体积：官方插件 20–200 KB，Node 约 30–45 MB，所以 `--offline` 单列一个开关，不默认。

## 没做、留给以后的

- `.fuyu-profile` 文件关联（双击打开）：要改 `tauri.conf.json` 的 `bundle.fileAssociations` 和 MSIX 清单，等发版窗口再做。
- 签名的生成和核对、`ctx.storage` 快照（等 E119.17）、离线包（M8）。
- `--yes` 不等确认直接应用：故意不做，配置包能装插件，从网址来的尤其要人看一眼。
