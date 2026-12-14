# 长期能力方案：系统右键与文件关联、托盘卡片、手机端卡片、组织私有源（E119.24）

> 状态：**方案草案**（2026-12-11 起草）。第一节（系统右键与文件关联）由总管在用户睡觉时按推荐项代定并已实现（E119.24.1，做了层 0、层 1 和一个固定的右键入口，macOS 不做服务菜单），其余三节仍等用户定。来源：[插件开发者差距分析](../../research/plugin/plugin-developer-gap-analysis.md) 的 S10、U10、U11、M9（第 24 项，P2）。验收是「每项先写方案交用户定，再拆成各自的任务」，所以这份文档只写做法、契约、风险和要用户定的问题，不含实现。四项相互独立，用户可以只定其中几项；每项各有一个 issue 和一个子任务，标 `needs: user`，用户定了再开工。

## 先看现状（2026-12-11 核对过代码）

| 项 | 现状 | 对方案的影响 |
|---|---|---|
| 系统右键、文件关联 | 清单没有 `fuyu.fileHandlers`；没有拖进岛的放下事件给插件。已有两个先例：`.fuyuaction` 用 `tauri.conf.json` 的 `bundle.fileAssociations` 静态声明（安装包、MSIX、Mac `Info.plist` 各一份）；旧的 `.json` 候选由启动时往 `HKCU\Software\Classes\.json\OpenWithProgids` 写 ProgId（只在非开发 lane）。文件交给岛的路径是 `plugin_kernel/package_open.rs`（命令行参数、单实例转发、macOS `RunEvent::Opened` 三条） | 文件进岛的入口已有，缺的是「按插件声明分发」和「系统菜单项」 |
| 托盘卡片 | 2026-12-03 已定「不做组件插槽」，改成命令出现在菜单（`fuyu.commands[].menus: ["tray"]`，已做，`tray_menu/commands.rs`，最多 8 条）；托盘窗口不连插件宿主，状态布局按块排 | 真正的「卡片」要换思路：不在托盘窗口里跑插件代码，由宿主把**数据**推给 Rust，托盘窗口只画 |
| 手机端卡片 | **已经做了大半**：`mobile-bridge` 的 `fuyu.mobile/v1`（E113.12）登记 `status` / `list` / `controls` 三种卡片，手机 App 的 `PluginCard.tsx`（E113.14）渲染，官方天气插件是示例。差距分析写这条时（12-10）还没做 | 这项不再是「从零做三种卡片」，剩下的是和声明式视图（E119.7/8）对齐、真机验收和几个缺口，见第三节 |
| 组织私有源 | 市场客户端 `createMarketService`（`src/desktop/ui/features/updater/host/market.mjs`）只有一个 `indexUrl`、一个编进 Rust 的 `DEFAULT_TRUST`（索引密钥一把、撤销密钥一把）、一份 `lastSerial` 和一个缓存目录 | 要改成「多个源，每个源自己的信任根、serial、缓存」，核心验签代码（`packages/plugin-market`）已经是纯函数，可以复用 |

四项的先后建议：**手机卡片对齐（小）→ 组织私有源 → 托盘卡片 → 系统右键**。前两项基础已在；托盘卡片要先和手机共用卡片词汇；系统右键成本最高、风险最大，放最后，且建议先只做不碰系统的一半（拖进岛和「打开方式」）。

---

## 一、系统右键和文件关联（S10，P1 一半、P2 一半）

### 要解决什么

作者想做「在资源管理器 / 访达里选中文件 → 右键 → 交给我的插件处理」（压缩图片、上传图床、转格式、加到文件中转）。现在文件只能经「拖进文件中转」或 `.fuyuaction` / `.fuyu-profile` 这类浮屿自己的类型进岛，插件拿不到。

### 做法：分三层，一层一层交付

**层 0：清单声明 + 拖进岛（不碰系统，P1）**

- 清单新字段 `fuyu.fileHandlers`：

  ```json
  { "fuyu": { "fileHandlers": [
    { "id": "compress", "title": { "zh-CN": "压缩图片", "en": "Compress images" },
      "extensions": ["png", "jpg", "jpeg", "webp"], "command": "images.compress", "multiple": true }
  ] } }
  ```

  `command` 指向同一清单 `fuyu.commands[]` 里的命令；`extensions` 不带点、小写、最多 32 个；`multiple` 默认 `false`。宿主按命令的 `run` 调用，参数 `args.files: string[]`（绝对路径，最多 200 个）和 `args.source: "drop" | "open-with" | "context-menu"`。
- 岛接受把文件拖到岛上：展开态时岛上出现「用 X 处理」的落点（只列扩展名匹配的 handler），折叠态拖到岛上自动展开（沿用文件中转的做法）。多个 handler 都匹配时让用户选。
- 路径授权：交给插件的路径只对这一次调用有读权限（临时授权，不给目录遍历，不给写）；写回要走已有的 `ctx.fs` 授权。

**层 1：文件关联和「打开方式」（Windows 注册表 / macOS 文档类型，P1）**

- 不抢默认程序：和 `.json` 的做法一样，只把浮屿登记成「打开方式」候选，永远不改某个扩展名的默认程序。
- Windows：宿主在非开发 lane 启动、以及插件启用 / 停用 / 卸载时，对账一遍 `HKCU\Software\Classes\Applications\fuyu.exe\SupportedTypes` 和各扩展名的 `OpenWithProgids`，只写 HKCU，不需要管理员权限。ProgId 统一叫 `Fuyu.File.<插件 id 的哈希>`，`shell\open\command` 指向 `fuyu.exe --shell-open <插件> <handler> "%1"`。
- macOS：文档类型要写进 `Info.plist` 的 `CFBundleDocumentTypes`，是**打包时静态**的，插件运行时没法加。所以 macOS 只能走固定入口：`Info.plist` 声明一个通配的 `public.data`（`LSHandlerRank` 为 `Alternate`），文件经 `RunEvent::Opened` 进来后，岛弹「用哪个插件处理」的选择面板。

**层 2：系统右键菜单（P2，成本最高）**

两个平台的能力差别很大：

| | Windows | macOS |
|---|---|---|
| 旧右键菜单（Win10 和 Win11「显示更多选项」） | 往 `HKCU\Software\Classes\*\shell\Fuyu.<id>`（或按扩展名 `SystemFileAssociations\.png\shell\…`）写静态 verb，`command` 同上，`MultiSelectModel=Player` 保证选多个文件时只起一次。纯注册表，不要 DLL | 无 |
| Win11 新右键菜单 | 必须是 `IExplorerCommand` COM 组件，而且要有包身份：要么 MSIX 包里用 `desktop4:FileExplorerContextMenus` 声明（**包清单是静态的，不能随插件动态增减**），要么给非打包程序加 sparse package。成本和风险都高 | — |
| 访达右键 | — | 三条路：① `Info.plist` 的 `NSServices`（静态，一个固定的「用浮屿处理」）；② 往 `~/Library/Services/` 写 Automator 快速操作（`.workflow`，可动态、每插件一个，出现在右键的「快速操作」里）；③ Finder Sync 扩展（appex，要沙盒、单独签名公证，只对被监视的文件夹生效，最重） |

### 推荐

- **右键入口只做一个固定的「用浮屿处理…」**，不是每个插件一项：Windows 一个静态 verb（旧菜单）；macOS 一个 `NSServices` 条目。点了以后文件交给岛，岛弹出匹配的 handler 列表让用户选（和拖进岛是同一个面板）。好处：注册表和系统菜单里永远只有一组固定的键，插件增减不用动系统，卸载清理只有一个入口，Win11 新菜单没有也不是缺陷（用户用「显示更多选项」或拖进岛）。
- 按插件各占一项的做法（Windows 静态 verb 级联、macOS Automator）留作以后：键多、清理难、右键菜单会被塞满。
- Win11 新菜单（IExplorerCommand）和 Finder Sync 不做。

### 和 `fuyu://` 深链的关系

- **不用深链传文件路径**：深链总长上限 2048，选 100 个文件放不下；路径放进 URL 还要处理编码、盘符和中文；任何网页都能构造深链，而文件路径只应由用户在资源管理器里的操作产生。
- 文件走命令行参数 `--shell-open`，经单实例转发进来，和现有 `package_open::find_in_args`（命令行）、单实例回调、`RunEvent::Opened` 是同一组三条入口，新增一个解析模块 `shell_open.rs`，格式不对的参数弹「格式不对」提示，不落回唤起岛屿。
- 深链 `fuyu://plugin/<scope>/<name>/…` 保持原样（插件自己的路径入口）。两者共用「首次从外部打开某插件要用户确认」的机制：沿用 `plugin-link-approvals.json`，字段另起 `fileHandlers`，不和深链的同意混在一起。
- Windows 注册表值里 `fuyu.exe` 的路径和 `fuyu://` 协议用同一份「当前可执行文件」判定，开发 lane 一律不写（`url_protocol.rs` 已有这条规则）。

### 对外契约变化

- 清单新字段 `fuyu.fileHandlers[]`（`@fuyu/plugin-manifest`、`fuyu-plugin check`、vscode-extension 的 schema 同步；错误码如 `file-handler-command`、`file-handler-extension`）。
- 命令 `run` 的参数多 `files` 和 `source`；`ctx.commands` 不变。
- 命令行新参数 `--shell-open`；新 Tauri 命令 `list_file_handlers(extensions)`（岛的选择面板用，只回应岛窗口）。
- 新的账本文件 `<fuyuHome>/shell-integration.json`：记「宿主写了哪些注册表键 / 服务文件」，启动时对账、卸载时按它清理。
- 权限：安装确认里新增一行「可以出现在资源管理器 / 访达的右键菜单里，并读取你选中的文件」；市场审核对声明了 `fileHandlers` 的插件标黄。
- 登记进 `docs/architecture/contracts.md`（注册表键、命令行参数、事件）和 `platforms.md`。

### 卸载与清理

- 账本 `shell-integration.json` 是唯一的清理依据：插件停用 / 卸载、整个浮屿卸载、关掉「系统右键」总开关时，都按账本删键，删不掉的下次启动重试。
- 浮屿卸载：NSIS 卸载程序删固定键 `HKCU\Software\Classes\*\shell\Fuyu`、`Applications\fuyu.exe`、所有 `Fuyu.File.*` ProgId（和现有 `.fuyuaction` 的卸载清理并列）；MSIX 卸载由系统清理包内声明。macOS 的 `NSServices` 随 App 删除，跑一次 `/System/Library/CoreServices/pbs -flush` 即可，不必强制。
- 总开关：设置里「系统右键和文件关联」，默认关；用户打开后才写注册表。

### 风险

1. **杀软误报**：往 `HKCU\Software\Classes\*\shell` 写键像典型的右键劫持；缓解：默认关、只写固定的一组键、键名带 `Fuyu`、代码签名（SignPath 已在申请）。
2. **多选触发多个进程**：不设 `MultiSelectModel` 时资源管理器对每个文件起一次进程；已用单实例转发兜底，但仍要设 `Player` 并对 200 个上限截断。
3. **开发 lane 与正式版混写**：两套可执行文件同时存在时键指向谁；已有 `url_protocol.rs` 的先例（只在非开发 lane 写），照做并写进测试。
4. **macOS 的 Services 缓存**：新装的 App 有时要注销重登才出现；文档里要写。
5. **安全**：文件路径是用户产生的，但文件**内容**不可信；插件拿到的是路径，宿主不解析内容；`.exe`、`.lnk`、`.bat` 一类扩展名一律不许作为 `extensions`（`check` 报 `file-handler-dangerous`）。
6. **本机测不了**：Win11 新旧菜单、杀软行为、macOS 公证后的 Services，都要真机实测；按用户定的规矩全由 AI 在 winrel 和 Mac 上做，只是动 winrel 界面要等用户点头。

### 要用户定的问题

**Q1.1 右键入口做到哪一层？**

- A（推荐）：层 0 + 层 1 先做（拖进岛、清单声明、「打开方式」），层 2 只做**一个固定的「用浮屿处理…」入口**，下一个版本再做。
- B：只做层 0（拖进岛），系统菜单一概不碰。最稳，但作者要的「右键」没有。
- C：层 2 做成每个插件各占一项（Windows 级联菜单、macOS Automator 快速操作）。体验最像原生，但清理难、菜单易被塞满。

**Q1.2 Windows 11 新右键菜单（IExplorerCommand + 包身份）做不做？** 推荐不做：需要 MSIX 或 sparse package，包清单静态，和插件动态增减冲突；旧菜单在「显示更多选项」里够用。

**Q1.3 「打开方式」会不会把浮屿推给用户？** 推荐只登记候选、永不改默认程序，并且总开关默认关。

**拆出的任务**：E119.24.1（一个任务，内部按层 0、层 1、层 2 固定入口分提交；范围按 Q1.1 的答案定）。

---

## 二、托盘卡片插槽 `tray-menu.card/v1`（U10，P2）

### 要解决什么

托盘（macOS 是菜单栏）弹出的卡片目前只有内置内容，插件只能放命令行（最多 8 条）。作者想在托盘里放一张状态卡片：番茄钟剩余时间、下一个日程、下载进度。`kernel-plan.md` E88.3.4 第 2 项原计划做 `tray-menu.card/v1`，2026-12-03 决定改成命令菜单，因为托盘窗口不连插件宿主，「窗口里跑插件组件」要接整套窗口令牌和构建目标，弹窗每次打开都要加载。

### 做法：宿主推数据，托盘窗口只画

沿用 `tray_menu_set_commands` 已经跑通的模式：岛窗口一直开着，宿主经岛把数据交给 Rust，Rust 存着，托盘窗口打开时读。不在托盘窗口里执行任何插件代码。

- 插槽 `tray-menu.card/v1` 在清单里声明：`fuyu.slots["tray-menu.card/v1"]: [{ id, title }]`，每个插件最多 1 张、全部合计最多 4 张。
- 宿主代码 `ctx.tray.card(id).set(card)` / `.clear()`；`card` 是**卡片描述**，用和手机端相同的词汇（见下）。
- 卡片词汇：第三节手机端已有 `status`（大数字一行字）、`list`（最多 50 条，每条可带一个动作）、`controls`（按钮、开关、滑杆）。托盘卡片收其中的 `status` 和 `list`（最多 5 条）；`controls` 里只收按钮（托盘是弹窗，滑杆拖不稳）。**词汇抽成一份共用定义**（暂名 `surface-card/v1`，放 `@fuyu/plugin-services` 或 `plugin-manifest`），手机、托盘、以后的快速面板详情共用，各端各自裁剪。
- 动作：卡片上的按钮和列表项动作带 `command`（插件自己清单里的命令）和可选 `args`，点了经 `tray_menu_action` 的 `command` 动作回岛执行，和现在的托盘命令同一条路。不开新通道。
- 刷新：宿主只在内容变了时推；去抖 1 秒；托盘窗口没打开时只更新 Rust 里存的那份，不触发窗口重画。
- 排序和开关：设置里「托盘」页列出插件卡片，用户可以拖动排序、单张关闭；偏好存进已有的托盘卡片偏好（和内置卡片同一套 key），默认新卡片**关**（装完插件不会突然多一块）。
- 窗口大小：托盘窗口高度由 `tray_menu/place.rs` 按内容算，卡片加进来后上限（超过时卡片区滚动）要同步，折叠 / 展开 / 贴边 / 托盘隐藏几种状态都要测。

### 对外契约变化

- 清单插槽 `tray-menu.card/v1`（`services-and-slots.md` 的插槽表加一行，`plugin-cli check` 的 `INJECTABLE` 同步）。
- 宿主新接口 `ctx.tray.card`；Tauri 新命令 `tray_menu_set_cards`（只回岛窗口）和事件 `tray-menu-cards-changed`；托盘偏好的新 key 要登记进 `contracts.md`（localStorage key `fuyu-*` 的清单）。
- 共用词汇定义是新的对外类型（`.d.mts` 要写 JSDoc）。

### 风险

1. **托盘图标被隐藏时托盘卡片打不开**（Windows 默认把新图标收进溢出区）：这是现状，插件卡片只在卡片能打开时有用。写进文档，不另想办法。
2. **卡片词汇冻结太早**：手机端的卡片已上线，改字段要兼容。缓解：共用定义先把手机端现有字段原样收进来，新字段只加不改。
3. **每次推数据都要换一次进程边界**（宿主 → 岛 → Rust）：用去抖和「内容没变不推」控制；上限 4 张、每张 5 条保证数据量。
4. **Mac 菜单栏弹窗的外观**：和 Windows 托盘卡片风格要一致，需要真机截图验收（用户定的预览页流程）。

### 要用户定的问题

**Q2.1 做不做插件托盘卡片？**

- A（推荐）：做，按上面的「数据推送、托盘只画」；先收 `status` 和 `list`。
- B：不做，维持现状（命令进菜单），插件要显示状态靠岛。
- C：回到「窗口里跑插件组件」。不推荐，理由见 `kernel-plan.md`。

**Q2.2 新装插件的卡片默认开还是关？** 推荐默认关，在设置的托盘页里手动开。

**Q2.3 卡片词汇和手机端共用一份定义吗？** 推荐共用；代价是以后改字段要照顾两端。

**拆出的任务**：E119.24.2（`tray-menu.card/v1`；若 Q2.3 选共用，共用词汇定义由第三项的 E119.24.3 先落地，本任务依赖它）。

---

## 三、手机端 status、list、controls 卡片（U11，P2）

### 现状

差距分析（2026-12-10）写「照方案做三种卡片」时，E113.12–14 还没做。核对结果（2026-12-11）：

- 网关：`plugins/v3/official/mobile-bridge`，服务 `fuyu.mobile/v1`，`register({ surface, card? })` 登记，`card` 支持 `status` / `list` / `controls`，字段校验在 `src/mobileService.ts`；三档授权、审计、限速已有（方案见 [mobile-surface.md](../plugins/mobile-surface.md)）。
- 手机：`src/mobile/src/ui/computer/PluginCard.tsx` 画三种卡片，`core/surfaces.ts` 重新校验一遍字段（不信网关），按钮和开关经 `surfaces.call` 回到插件。
- 示例：官方天气插件登记 `now` 面板的 `status` 卡片。

所以这项**不是从零开始**，剩下的是：

1. **和声明式视图对齐**。差距分析要求「复用 5.1 的声明式视图」，而现在卡片词汇是 `mobile-bridge` 自己定的一套（`status`/`list`/`controls`），和 [command-views.md](../plugins/command-views.md) 的 `list`、`grid`、`detail`、`form` 是两套。同一个插件要给手机写一份卡片、给快速面板写一份视图，作者要写两遍。
2. **缺口**：卡片没有刷新节奏的约定（现在只在插件调 `register` 时更新）、没有图片、没有分页、`list` 最多 50 条但手机只画 5 条、没有空状态和错误状态的统一写法。
3. **验收**：E113.14 的真机验收（iOS 真机、安卓模拟器）是否覆盖了第三方卡片，要对着 `v3-progress/manual-checks.md` 核对。

### 做法

**一、命令视图上手机（对齐声明式视图）**

- 声明式视图的 `list`（只读部分）直接可以当手机的 `list` 卡片：清单 `fuyu.mobile.surfaces[]` 多可选字段 `view: "<命令 id>"`，网关用同一个命令的视图提供者取数据，把 `ViewList` 裁剪成手机卡片（标题、副标题、图标名、最多 3 个 accessory 的文字、每条最多一个动作）。作者只写一份视图，岛的快速面板和手机各自画。
- 视图里的动作映射到 `surfaces.call` 的档位：动作默认算**可写**档；标了 `destructive` 的算**控制**档；这样手机端的三档授权不用改。
- `status` 和 `controls` 在声明式视图里没有对应类型：保留 `fuyu.mobile` 自己的 `card` 登记方式，不往视图协议里加。
- 共用的卡片词汇定义（见第二节）同时给托盘用，所以手机端的 `card` 描述抽成共用类型，字段原样保留。

**二、补缺口**

- 约定刷新：登记卡片的插件用 `publish` 更新，网关给每张卡片记 `updatedAt`，手机显示「x 分钟前」，超过 `staleAfterMs`（卡片可声明，默认 10 分钟）变灰；手机下拉刷新触发 `surfaces.call` 的约定方法 `refresh`（可选实现）。
- 图标：现在手机只认几个固定图标（`iconFor` 里只有 sun、cloud 等），补一张固定图标名对照表（与岛上内置图标名同源），不接受插件传图片。
- `list` 超过 5 条时手机点开「查看全部」整页显示，不再截断成 5 条。

### 对外契约变化

- 清单 `fuyu.mobile.surfaces[].view`（可选）；`staleAfterMs`、`refresh` 约定；手机端 `surfaces.list()` 返回的卡片多 `updatedAt`。
- 全部向后兼容：旧岛屿忽略 `view`，旧手机 App 忽略新字段。`mobile-bridge` 版本升到下一个小版本，`mobile-surface.md` 同步更新。
- 市场审核沿用现有规则（只读面板标黄，含可写 / 控制档标红），`view` 的动作按映射后的档位算。

### 风险

1. **视图里的动作可能很多**：手机只收「动作列表的第一个主动作」，其余不上手机，避免误触。
2. **视图提供者耗时**：10 秒超时的上限比手机卡片刷新慢；网关缓存最近一次结果，手机先看缓存。
3. **词汇共用牵一发动全身**：改共用类型要同时发手机 App、岛和 `mobile-bridge`，三者版本不同步时手机端要降级（已有「不认的字段当没有」的做法）。
4. **手机端审核**：App Store / Google Play 对「执行远程内容」敏感；卡片只是数据，不执行代码，现有设计已满足，不要引入网页视图。

### 要用户定的问题

**Q3.1 要不要把声明式视图的 `list` 接到手机？**

- A（推荐）：接，作者写一份视图两处用；`status` 和 `controls` 继续用 `card` 登记。
- B：不接，两套词汇并存，手机只用现有三种卡片。省事，作者要写两遍。

**Q3.2 视图动作上手机的默认档位？** 推荐默认「可写」，`destructive` 的算「控制」。备选：全部算「控制」，更保守但手机上几乎都要二次确认。

**Q3.3 现有三种卡片的真机验收（iOS 真机、安卓模拟器）算在这个任务里做吗？** 推荐算，一并出一份清单交给 AI 在两台机器上做（沿用用户定的「测试全交给 AI」）。

**拆出的任务**：E119.24.3（对齐声明式视图、共用卡片词汇、补缺口、真机验收）。

---

## 四、组织私有源：第二个团队签名索引（M9，P2）

> 状态（2026-12-11）：**已实现**（E119.24.4，issue #1979）。总管在用户睡觉时按下面的推荐项代定，用户可改：Q4.1 做；Q4.2 选 A（源钉住加官方名字空间保护，同名冲突官方优先）；Q4.3 只允许 https；Q4.4 用户在设置里手动填公钥并二次确认，不静默预置，不做远程下发和自动发现；默认没有私有源，验签不过整个源不加载，审核等级不因私有源放宽。实现说明见 [v3-market.md](../plugins/v3-market.md#团队源)，用户和团队的用法见 [team-source.md](../../plugins/team-source.md)。和下面方案的差别：配置文件放在 `plugins-v3/data/updater/market-sources.json`，不在家目录；第一版没做 `.fuyu-source` 文件和 `fuyu://market/source` 链接导入、配置包预置、`plugin-cli` 的 `source` 命令、市场搜索的「来源」筛选；两个团队源同名时不是都列出而是都不上列表（界面按插件名当键，先保安全）；换源要先卸载再装，没有一键换源；手机端、统计、离线包没改。以下是当时的方案原文。

### 要解决什么

公司或团队想分发自己的内部插件，不经过公开市场；同时仍要保证来源可验证。照 Raycast Teams 的做法：用户（或管理员预置）加一个团队源，界面标「来自 X 组织」。

### 做法

**源的概念**

- 现在的市场是一个隐含的「官方源」。改成显式的**源列表**：每个源有 `id`、显示名、`indexUrl`、`revokedUrl`、信任根（`index` 和 `revocation` 公钥）、自己的 `lastSerial` 和缓存目录（`plugins-v3/data/updater/sources/<id>/`）。官方源是内置的，不可删除、不可改信任根，来源标识 `official`。
- 团队源的索引格式**和官方一模一样**（`index.v3.json` + `.sig`，同一个 `validateIndex`），所以团队自己用 `fuyu-plugins` 的 CI 模板和 `fuyu-plugin` 的签名命令就能搭，不需要新格式；撤销名单同理。
- 添加团队源：设置 → 插件市场 → 「添加团队源」，输入索引地址和团队的**公钥**（不是只填地址）；也支持一份 `.fuyu-source` 文件 / `fuyu://market/source?...` 链接导入，导入时同样弹确认，显示公钥指纹，要用户核对。
- 管理员预置：`<fuyuHome>/market-sources.json` 的预置文件（配置包 `.fuyu-profile` 可带源的**地址和指纹**，但密钥确认仍要用户在本机点一次，不静默生效）。

**信任规则**

1. **每个源只信自己的密钥**：团队源的密钥只能签这个源的索引和撤销名单；官方密钥只验官方源。同一把密钥不能同时出现在两个源的信任根里（沿用现在「索引和撤销不能同一把」的 `bad-trust` 规则，扩到跨源）。
2. **团队源不能冒充官方**：官方档位（`curation.tier = "official"`）、`publisher.official` 只在官方源里有效；团队源索引里出现这些字段当普通数据，界面不显示官方标识，`validateIndex` 对团队源强制 `official: false`。
3. **同名冲突**：插件包名全局唯一，不能两个源都提供同一个包名。规则：包名一旦从某个源装过，**源被钉住**（和作者签名的 pin 同一套思路），换源要用户确认并走「重新上架」同级的提示；两个源同时提供同名插件时，市场里按源分组都列出，来源标签区分，默认**不自动选**。官方源的名字空间受保护：团队源不能提供 `@fuyu/*` 和官方已有的包名（检查在客户端，违反的条目整条忽略并在源详情里提示）。
4. **作者签名照常**：第三方插件仍要 `authorSignature`（官方源之外没有「受保护的 main」这个证明），团队源的插件作者密钥由团队自己维护；客户端的作者 pin 机制不变，pin 记录里带上源 id。
5. **撤销和过期**：每个源独立的撤销名单、独立的 serial 回退检查、过期规则（索引 7 天、撤销 90 天）；一个源失败（过期、签名坏）只影响这个源，不拖累官方源；插件页对来自失败源的已装插件标「来源异常」，不自动卸载，但**暂停该源的自动更新**。
6. **安装确认**：来自团队源的插件，安装确认第一行写「来自 X 组织（团队源，非浮屿官方审核）」，沿用「作者或密钥已更换」那套多一次确认的做法；市场审核（`plugin-review`）不适用，风险等级由团队源自己的 CI 标，客户端对团队源一律按「未经审核」处理，权限弹窗照旧。
7. **合并显示**：市场列表默认合并展示，每张卡片右上角标来源（官方 / X 组织）；搜索和筛选加「来源」维度；官方源的推荐、统计（`stats`）、`curation` 只用于官方条目。
8. **镜像和代理**：团队源**不走**官方镜像表（镜像是为 GitHub 访问设计的，且会引入第三方改内容的风险，哈希校验之外不可信）；走系统代理设置。团队源想要内网分发时，源地址就是内网地址，客户端允许 `http` 吗？推荐只允许 `https`（见 Q4.3）。

### 对外契约变化

- `market/v1` 的快照多 `sources[]`（`{ id, name, official, status, serial, updatedAt }`），`catalog` 的条目多 `source`；新方法 `addSource` / `removeSource` / `refreshSource`（只应答设置窗口）；新错误码 `source-conflict`、`source-untrusted`、`source-official-name`。
- 配置：`<fuyuHome>/market-sources.json`（新文件，登记进 `contracts.md` 和 `data-storage.md`）；深链 `fuyu://market/source`（新格式，规则同 `market_link.rs`：长度、字符集、大小写）。
- `plugin-market` 包：`openIndex` 已经接受 `trust` 参数，改动集中在 `createMarketService`（目前把 `DEFAULT_TRUST`、单一 `indexUrl` 和单份 state 写死）和 `marketStore.mjs` 的 state（`lastSerial`、`revocations`、`trustedAuthors` 要按源分开；旧 state 迁移成「官方源」那一份）。
- `plugin-cli` 增加给团队用的命令（`fuyu-plugin source keygen` / `source publish`）和一份「搭团队源」文档（`docs/plugins/` 下，对外）。
- 手机端、统计、断网兜底（离线包）要确认不假设「只有一个源」。

### 风险

1. **这是信任模型的变更**：本质是「让用户加第二把信任根」，错的实现等于给了任何团队源提权。上面第 1–3 条是底线，要有专门的单测（团队源签官方包名被拒、官方字段被忽略、跨源同密钥被拒）并过一遍 `docs/architecture/plugins/v3-guarantees.md` 里的保证清单。
2. **同名包的供应链攻击**：团队源提供和官方同名的包让用户升级。靠源钉住 + 官方名字空间保护 + 不自动跨源更新防住。
3. **用户被社工加源**：有人发「加这个源领福利」。缓解：加源必须填公钥、弹确认、显示指纹；不支持从网页一键静默添加。
4. **复杂度**：state 迁移和多源缓存是主要工作量；官方源路径要保持**行为完全不变**（现有回归页和测试不改断言）。
5. **和官方版本更新通道的关系**：浮屿自身的 updater 与插件市场分开，团队源**不能**提供浮屿本体更新，只管插件；这条写进代码和文档。

### 要用户定的问题

**Q4.1 要不要做组织私有源？** 推荐做，但放在手机卡片对齐之后；是否要在近期做取决于有没有真实的团队用户（目前没有人提过需求）。备选：不做，等有人要。

**Q4.2 同名包冲突怎么处理？**

- A（推荐）：源钉住，换源要确认；两源同名都列出，不自动选；官方名字空间保护。
- B：团队源完全不允许和官方同名（简单，但团队想 fork 官方插件改内部版就不行，只能改名）。

**Q4.3 团队源允许 `http` 吗（内网环境）？** 推荐只允许 `https`；确有内网需求再加「允许内网 http」的单独开关，默认关。

**Q4.4 加源的入口：** 推荐设置里手动填公钥 + 链接导入，都要确认；配置包只带地址和指纹，不带信任。备选：允许管理员用注册表 / 配置文件预置并静默生效（企业场景，但绕过用户确认，风险高，不推荐）。

**拆出的任务**：E119.24.4（源列表与多源状态）为主任务；`plugin-cli` 搭源命令和对外文档可作为它的后续子项，等主任务做完再拆。

---

## 汇总：要用户定的事、推荐、拆出的任务

| 项 | 要定的 | 推荐 | 任务 |
|---|---|---|---|
| 一、系统右键 | Q1.1 做到哪层 | 层 0 + 层 1 先做，右键只做一个固定「用浮屿处理…」入口 | E119.24.1 |
| 二、托盘卡片 | Q2.1 做不做；Q2.2 默认开关；Q2.3 词汇共用 | 做，数据推送、托盘只画；默认关；共用 | E119.24.2 |
| 三、手机卡片 | Q3.1 视图 `list` 接不接手机；Q3.2 动作档位；Q3.3 真机验收 | 接；默认可写、destructive 算控制；一并验收 | E119.24.3 |
| 四、组织私有源 | Q4.1 做不做；Q4.2 同名冲突；Q4.3 http；Q4.4 加源入口 | 做（晚一点）；源钉住；只 https；手动填公钥 | E119.24.4 |

四个子任务都标 `needs: user`：用户在 issue 里回答选项后，任务才能开工。四项相互独立，顺序是建议不是依赖，唯一的耦合是第二、三项共用的卡片词汇定义（建议由第三项先落地，托盘卡片复用）。
