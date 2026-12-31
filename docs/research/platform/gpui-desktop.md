# 要不要给浮屿加一个 GPUI 外壳：值不值得做、做到什么范围

> 日期：2026-12-12。问题：用 GPUI 给浮屿做一个实验外壳，能不能降低常驻内存、让岛的动画和窗口行为更接近原生；值得做的话做到哪一档，Rust 内核怎么共享，插件怎么办。范围：本仓库已有的调研和实测（直接引用，不重做）；对 `src/desktop/tauri` 的只读统计；GPUI、gpui-kit、GPUIX、OpenTaskbar 的源码、issue 和发布记录（2026-12-12 克隆）；Discord 的报道。**没有运行任何 GPUI 程序，GPUI 的内存数字都来自别人的测量或推算。** 后来的实测见 [阶段 0 实测](../../investigations/performance/gpui-spike.md)。相关任务：`E113.11`（已立项，见 [PRD](../../architecture/native-bridge-and-multishell-prd.md)）。

> 2026-12-12 更新：**用户已定用 GPUI**，实施方案见 [gpui-shell-plan.md](../../architecture/history/gpui-shell-plan.md)。读了两个 GPUI 岛的源码后，这里有四处以那份为准：GPUI 和网页窗口可以同进程（不经过 Tauri，直接用 wry）；Windows 上按形状穿透有现成做法；GPUI 自带弹簧动画；能在后台截图做回归测试。

> 读法：每条结论后面标「已核实」（读到源码、原页或本仓库实测）、「推断」（由已核实的事实推出来）、「未核实」（没有可靠来源，要靠原型回答）。

几个词先说明：

- **GPUI**：Zed 编辑器团队做的 Rust 界面框架，直接用显卡画界面，不经过浏览器。
- **WebView**：系统自带的嵌入式浏览器，Windows 上叫 WebView2，Mac 上叫 WebKit。浮屿现在所有窗口都是它画的。
- **外壳**：负责窗口和画面的那一层。**内核**：不管画面的那一层，包括待办、剪贴板、AI 会话、同步、插件服务等。
- **插件宿主**：单独的 Node 进程，所有插件的后台代码跑在里面。

## 一页结论

**推荐：现在选 A（继续 Tauri），同时把内核从 WebView 里剥出来；B（只把常驻的岛换成 GPUI）先做 3–5 天原型，过线才立项。C 和 D 不做。**

理由：

1. **B 的上限确实高。** Windows 收起闲置时，WebView2 一组进程占 400–410 MB，占全部 500–565 MB 的七成以上。只有让它整组退出，才省得下来；A 的现有计划只瞄准再省约 35 MB。
2. **但 B 很容易白做。** 只要还有一个 WebView 窗口常驻，WebView2 的底噪就回来约 150–220 MB。剪贴板窗口现在为了 Win+V 秒开就是常驻的。不处理它，B 的净收益会从 280–350 MB 掉到 60–200 MB。
3. **最大的工作量不在 Rust。** Rust 里约 82% 的代码行碰不到 Tauri。真正拆不动的是写在岛的 WebView 里的 TypeScript：后台协调逻辑、115 个 `fuyu-*` 存储键、所有页面。之前几份调研都只数了 Rust，这点没说清。
4. **GPUI 的前提变好了，但没好到能直接上。** 它 12-09 才拆成独立仓库，仍是 1.0 之前的版本。点击穿透、Windows 上不抢焦点、托盘、全局快捷键都要自己补。
5. **用 GPUI 做常驻岛的先例很少，也不成熟。** 只找到两个，都是 3 star：Mac 的 notchling 和 Windows 的 codenotch-windows，后者的穿透函数注明没验证过。openNook 用过 GPUI，2.0 换成了别的框架。约 700 star 的 OpenTaskbar 只用 GPUI 画设置窗口，常驻的岛是手写的 Win32。（2026-12-12 更正：初稿写的是「没有先例」，详见[灵动岛技术栈统计](../product/dynamic-island-desktop-projects.md)。）

**有一条更便宜的路要和 B 一起测，叫它 B′：** 只把收起时的胶囊换成原生绘制，展开仍用现在的 WebView，闲置一段时间后销毁 WebView。现有页面和插件页面都不用重写，长时间收起时能省的和 B 差不多。代价是销毁后第一次展开会慢，可能要几百毫秒。

**不管最后做不做 GPUI，第一步都一样**：PRD 的 M1.3，把后台逻辑从 `main` 窗口搬出来，让岛关掉后 WebView 能真正销毁。建议现在就立项。

## 和已有结论的关系

### 加 GPUI 外壳算不算违背之前的决定

| 之前的决定 | 现在怎么看 |
|---|---|
| 几份调研都建议留在 Tauri（[框架普查](desktop-frameworks.md)、[原生插件架构](../plugin/native-plugin-architecture.md)、[.NET 重写](dotnet-rewrite-cross-platform.md)） | **不违背。** 它们反对的是整个重写，也就是这里的 C 和 D。.NET 那份的第 3 步本来就建议「只有岛做原生层小样，其余不动」，等于 B 的原型 |
| PRD 非目标第 4 条：不推倒重写现有灵动岛，渐进剥离后台职责 | **原型不违背，正式做 B 就违背。** 原型放在仓库外，现有岛不动。B 要重画整个岛，真要立项得先改这条，由你拍板。B′ 只换收起的胶囊，冲突小得多 |
| PRD 方向「一个内核 + 多个外壳」 | **方向一致。** GPUI 可以是其中一个外壳 |

### 哪些前提变了，哪些没变

| | 内容 | 状态 |
|---|---|---|
| 变了 | GPUI 2026-12-09 从 Zed 拆成[独立仓库](https://github.com/zed-industries/gpui)，同日发布 0.3.0，Zed 说希望更多公司共管（[公告](https://zed.dev/blog/gpui-own-repository)） | 已核实 |
| 变了 | Discord 用 GPUI 重写桌面端，早期 Windows 版截图约 290 MB（[报道一](https://shiftdelete.net/en/discord-rust)、[报道二](https://mlq.ai/news/discord-is-rebuilding-its-desktop-app-in-rust-to-cut-memory-use/)）。只是一张截图，不是基准；嵌入的网页内容仍用系统 WebView | 二手报道 |
| 变了 | [gpui-kit](https://github.com/longbridge/gpui-kit) 组件库到 0.13.0，75 个以上组件 | 已核实 |
| 没变 | GPUI 仍是 1.0 之前。发布 0.3.0 三天后，更新日志的「未发布」里又有了不兼容改动，包括平台包改名 | 已核实 |
| 没变 | 画不了网页。现有插件界面全是 React + CSS + SVG | 已核实 |
| 没变 | 插件宿主（65–80 MB）省不掉 | 已核实 |

### 旧文档里过时或对不上的地方

- [原生插件架构](../plugin/native-plugin-architecture.md)写 crates.io 上的 GPUI 停在 0.2.2，**已过时**，现在是 0.3.0。
- 「约 61% 的 Rust 行数所在文件不提 Tauri」：**重新数，含测试是 59–61%，不含测试是 55%。** 但按文件数低估了可共享的部分，见问题 2。
- 「78 个文件、约 1.56 万行碰窗口类型」：**偏低。** 现在不含测试有 131 个文件、3.3 万行的文件碰窗口类型。口径是整个文件的行数，真正碰窗口的代码行少得多。
- .NET 调研说 Mac 上没什么可省，依据是 Tauri 空应用只占 97 MB。**对浮屿不成立**：Mac 正式版实测 355–360 MB，其中 WebKit 约 200 MB（[Mac 内存](../../investigations/macos/macos-memory.md)，2026-11-20）。

## 问题 1：四档怎么选

### 算内存用的底数

Windows 正式版，收起闲置（[内存优化计划](../../investigations/performance/memory-optimization-plan.md)，2026-12-11 实测）：

| 进程 | 占用 | 换成 GPUI 后 |
|---|---|---|
| WebView2 渲染进程 ×2（岛 + 剪贴板预热） | 约 175 MB | 没有 WebView 窗口时消失 |
| WebView2 显卡进程 | 约 185 MB | 同上 |
| WebView2 浏览器进程 | 40–50 MB | 同上 |
| 插件宿主 node | 65–80 MB | 不变 |
| `fuyu.exe` | 35–75 MB | 不变 |
| **合计** | **约 500–565 MB** | |

**GPUI 自己占多少（估计，要靠原型核实）**：Windows 取 60–120 MB，Mac 取 50–90 MB。依据：

- Windows 上一个 1100×720 的空窗口，私有内存约 37–40 MB；没有可见窗口时约 26 MB（[gpui#392](https://github.com/zed-industries/gpui/issues/392)，别人的测量）。
- 画曲线用的中间纹理，1600×1000 的窗口约 33 MB（[gpui-kit#3863](https://github.com/longbridge/gpui-kit/issues/3863)）。按面积折算，岛的窗口（820×460，150% 缩放）约 18 MB。
- Mac 上 400×300 的小程序 28 MB，1200×800 为 55 MB（[gpui#13](https://github.com/zed-industries/gpui/issues/13)）。带组件库的程序高得多，1458×1038 的 2 倍屏窗口是 115–166 MB（[gpui-kit#3946](https://github.com/longbridge/gpui-kit/issues/3946)）。
- 剩下的是给中文字形、图标和应用数据留的余量，这部分是推断。

**只要还有一个 WebView 窗口常驻，会回来多少**：浏览器进程 40–50 + 显卡进程底噪 70–110 + 每个页面 40–60，合计 **150–220 MB**（推断；显卡底噪取自同一台机器上别的应用，见[显卡进程内存](../../investigations/performance/gpu-process-memory.md)）。

### 四档对比（外加 B′）

工作量是粗估，单位是一个人全职的时间，没有按多会话并行折算。

| | A 继续优化 Tauri | B′ 只换收起的胶囊 | B 换整个岛 | C 全部换，复杂插件页用 WebView | D 全部换，不用 WebView |
|---|---|---|---|---|---|
| Windows 常驻省多少 | 约 35 MB（显卡进程 185 → 150，是现有计划的目标，还没达到） | 长时间收起时 370–400 MB；剪贴板仍预热时 150–250 MB；展开和保温期间不省 | 280–350 MB；剪贴板仍预热时 60–200 MB | 280–350 MB，打开设置时也省 | 同 C |
| Mac 常驻省多少 | 未单独估 | 未单独估，上限是 WebKit 的约 200 MB | 110–160 MB | 同 B | 同 B |
| 工作量 | 几周 | 内核剥离 1–2 个月，加胶囊 1–2 个月 | 内核剥离 1–2 个月，加岛 5–8 个月 | 12–18 个月 | 18 个月以上 |
| 对插件的影响 | 无 | 小：只有收起条上的插件内容要改（26 个官方插件里 13 个用到） | 大：岛上的页面要改用描述式组件，或改在单独窗口打开 | 大：设置页也要改 | 最大：任意网页界面的插件全部失效 |
| 长期维护几套界面 | 1 套 | 1 套 + 1 个胶囊 | 岛 2 套（过渡期）+ 其余 1 套 | 2 套，直到 Tauri 版退役 | 同 C |
| 最大风险 | 省得太少 | 胶囊和 WebView 的交接会不会闪；销毁后首次展开慢 | WebView 没能整组退出，收益落空 | 工期拖垮新功能 | 丢掉插件市场 |

算法：

- B（Windows）= 400–410 − GPUI 的 60–120 = 280–350。剪贴板仍预热再减 150–220，得 60–200。
- B（Mac）= WebKit 约 200–209 − GPUI 的 50–90 = 110–160。**可能偏乐观**：后来一次修改在开发版上把收起时的显卡进程从 49 MB 降到 2 MB，正式版没重测。若正式版也有效，只剩约 45–90 MB 可省。
- B′（Windows）= 400–410 − 原生胶囊约 10–30（估计）= 370–400。
- C、D 的工期参考 [.NET 调研](dotnet-rewrite-cross-platform.md)里的重写先例：DevToys 17 个月，Wox 27 个月。浮屿界面现在约 27.8 万行 TS 和 CSS，其中设置窗口 4 万行。

### 为什么不是 C 或 D

- 设置、引导、截图都是低频窗口，关掉就销毁，换成 GPUI 对常驻内存没有帮助。
- 常驻收益和 B 一样，工作量是 B 的两倍以上。
- D 会让第三方插件失去写任意界面的能力，等于放弃「万物皆插件」的一半。

### B 档：GPUI 和 WebView 放一个进程还是分开

**分开。**

- **Mac 上照现在的写法，同进程行不通**：系统规定每个进程只有一个「应用对象」。GPUI 要求它必须是自己的子类，Tauri 底层的 tao 也要注册自己的子类，两个子类不可能同时是它（推断）。GPUI 源码的注释也写明，应用对象若不是由它创建，启动时就会缺数据。
- **Windows 上没有这个硬冲突，但也没人这么做（推断）**：两边都要自己跑消息循环。我们没找到把 GPUI 嵌进别人循环的公开接口或先例。
- 反过来让 GPUI 拥有循环、WebView 当子视图，有现成的 `gpui-webview`，但还是实验性的，Windows 上 GPUI 的内容盖不到 WebView 上面。

推荐结构：

```text
常驻进程：内核 + GPUI 岛（GPUI 拥有事件循环）
  ├─ 插件宿主 node（不变）
  └─ 按需启动：WebView 进程（Tauri），画设置、复杂插件页，用完退出
```

两个进程之间走本机通信，命令名和 JSON 形状照搬现有的 Tauri 命令，这样设置页基本不用改。**关键是 WebView 进程用完必须退出，不能只隐藏窗口。**

## 问题 2：内核怎么共享

### 推荐：先做共享 crate，需要时再加进程

crate 是 Rust 的代码包，两个外壳可以引用同一份，不用拷贝代码。

| 方式 | 好处 | 坏处 | 结论 |
|---|---|---|---|
| 共享 crate | 没有额外进程；能一步步抽；Tauri 版马上受益 | 两个外壳要一起编译 | **先做这个** |
| 独立内核进程 | 外壳崩了内核还在；换外壳不用重编 | 多一个常驻进程；643 个命令都要过进程边界；升级要处理版本不一致 | 现在不做 |
| 两者结合 | 内核以 crate 编进常驻进程，只有按需的 WebView 窗口走进程间通信 | 要维护一层通信 | **做 B 时用这个** |

### 耦合到底有多深

不含测试的 Rust 代码，按函数和类型统计（脚本启发式统计，误差几个百分点）：

| 类别 | 行数 | 占比 |
|---|---|---|
| 完全碰不到 Tauri | 120,670 | 81.5% |
| 只有 `#[tauri::command]` 这个标记 | 1,031 | 0.7% |
| 自己不用，但调用的东西会用到 | 8,558 | 5.8% |
| 直接用 | 17,745 | 12.0% |

所以「Rust 大部分能直接用」大体成立。**拦路的是另外三件事：**

1. **模块互相引用成一团。** 41 个顶层模块在一个循环依赖里，去掉碰 Tauri 的代码后仍有 19 个。crate 之间不允许循环引用，得先拆环。
2. **业务逻辑写在 WebView 里。** 岛窗口挂着 33 个功能的后台协调代码（`plugin/runners.tsx`），145 个前端文件直接调 Tauri 接口。大多数设置的主存储是 WebView 的 `localStorage`，`settings.json` 是由界面写出来的副本。GPUI 外壳没有 `localStorage`，这些设置就没有主人。
3. **窗口名被当成身份用。** 264 行代码用到窗口 label，有些拿它判断权限。

### 用什么接口隔开

| Tauri 的东西 | 现在怎么用 | 换成什么 |
|---|---|---|
| `AppHandle`（Tauri 的万能句柄） | 很多只是往下传；27 个全局变量存着它 | 内核不再出现它，只拿下面几个小接口 |
| 路径 | `home_dir` 约 80 处调用 | 现成的 `home_dir::current()`，本来就不依赖 Tauri |
| 异步任务 | 315 处里 245 处是 `spawn_blocking` | 直接换 tokio，机械替换 |
| 事件 | 104 处代码用到 `emit` | 内核定义带类型的事件和一个发送接口，外壳决定发给谁。待办的 `ANNOUNCE` 回调已经是这个样子 |
| 窗口 | 集中在岛、剪贴板弹窗、截图、托盘等 | 照 `plugin_windows.rs` 已有的 `WindowDriver` 接口做 |
| 命令 | 643 个标记，325 个不要任何句柄 | 函数体搬进内核，Tauri 侧留一行转发。现成模板是约 126 个 `#[host_service]`，它在编译时就禁止传 `AppHandle` |
| 主线程和快捷键 | 69 处 `run_on_main_thread` | 一个「在主线程跑」的接口 |
| 调用者身份 | 窗口 label | 明确的调用者类型（设置、岛、某插件） |

### 模块清单

读过关键文件的有 15 个，**其余按统计推断**，动手前要再看一遍。

| 类别 | 模块 |
|---|---|
| 可直接共享（约 1,700 行） | computer_control、integration_health、uninstall_cleanup、user_error、messages_plugin、theme_market、platform_support、fs_write、messenger_activation、platform。已经是独立 crate 的 `plugin-base`（插件宿主管理）也不依赖 Tauri |
| 解耦后共享，容易 | claude_usage、lyrics、calendar、todos、agent_status + agent_approval（互相引用，一起搬）、media_control、cc_connect、home_dir、settings_file、recording、device_events、system_levels、ssh_tunnel、system_widgets、reset_feed、profile、pets、caps_lock、phone_push、startup_trace、wallpaper、bluetooth_access、notification_diagnostics、custom_fonts、toast_notifications、shell_integration、shortcut_capture、device_use、ocr_language、dev_lane、rename_migration |
| 解耦后共享，较难 | plugin_kernel、sync、mail、local_api、wechat_reminders、qq_notifications、im_sources、app_notices、system（更新器除外）、win32 和 macos（要先把被它们引用的类型往下搬）、coexist、mcp_client、voice_input、timer |
| 一半一半，要拆开 | clipboard_history（存储和搜索共享，弹窗留外壳）、screenshot（抓屏和拼接共享，选区界面留外壳）、translation（翻译服务共享，弹窗留外壳）、file_shelf |
| 只属于 Tauri 外壳 | island、settings_window、onboarding_window、tray、tray_menu、side_dock、desktop_widgets、taskbar_host、taskbar_lyrics、tray_mark、tray_visibility、plugin_try_window、app_identity、emit_diagnostics、更新器、webview_* 一组、入口 lib |

### 抽取顺序

每一步 Tauri 版都照常构建、发布；不做 GPUI 时也各有用处。

| 步 | 做什么 | 不做 GPUI 也有的好处 |
|---|---|---|
| 1 | **把后台逻辑从岛的 WebView 搬到 Rust 或插件宿主**（PRD M1.3） | 用户能关掉岛，真正释放 WebView 内存 |
| 2 | 给设置找主人：`settings.json` 由 Rust 写，`localStorage` 变成缓存 | 少一类启动时的抢跑问题 |
| 3 | 抽最底层：`user_error`、`fs_write`、`home_dir` | 编译和测试更快 |
| 4 | 加事件、主线程、打开链接三个接口，异步换 tokio | 这些模块不启动 Tauri 就能测 |
| 5 | 把共用类型搬到 `win32` / `macos` 下面，拆掉循环，再抽平台 crate | 改一处少编一大片 |
| 6 | 抽插件开关表，再逐个搬容易的模块：claude_usage、lyrics、agent 两个、calendar、todos、media_control | 同上 |
| 7 | 最后拆剪贴板、翻译、截图 | **只有决定做 B 才值得** |

第 2 步的逻辑尽量搬到 Node 宿主，因为原来就是 TypeScript，不用改写成 Rust。

一个要早点验证的坑：`#[host_service]` 靠链接时自动登记。函数搬进别的 crate 后，如果没被外壳引用到，可能悄悄丢掉登记（推断）。

### 两个外壳装在同一台电脑上

**直接换个应用标识就同时跑，会出事。** 现有的隔离（`dev_lane`）只在开发版生效；快捷键让位（`coexist`）只在 Windows 生效。

| 冲突点 | 现状 | 后果 |
|---|---|---|
| 单实例 | 按应用标识判断 | 标识不同就拦不住两个一起跑 |
| 数据目录 | 都用 `~/.fuyu`，锁只防别的电脑 | 两边同时写待办、设置、剪贴板库，可能互相覆盖（推断） |
| 审批端口 | 被占用时换随机端口，并写回共享配置 | AI 代理的钩子可能指到错的外壳（推断） |
| AI 代理钩子 | 写同一份代理配置 | 后写的覆盖先写的（推断） |
| 快捷键 | 先到先得 | 第二个注册失败 |
| 凭据 | 服务名固定 | Mac 上签名不同可能弹钥匙串授权框（推断） |
| 开机自启、`fuyu://` 链接 | 名字固定 | 互相抢 |

建议：

- **实验期**：GPUI 外壳用自己的标识、自己的数据目录（不碰 `~/.fuyu`），不装钩子、不写自启、不登记链接。做法是把 `dev_lane` 扩展成正式的「外壳身份」，统一决定标识、目录、端口、凭据前缀和能不能碰钩子。
- **要取代时**：同一时间只许一个外壳运行，锁改成也防本机的另一个外壳，数据原地共用。
- **注意测试机**：只设 `FUYU_HOME` 隔离不了凭据、快捷键、自启和链接。

## 问题 3：旧界面的问题，哪些 GPUI 能解决

结论：**一半以上是我们自己的设计造成的，在 Tauri 版就能修，而且好几条已经修了。** 不能把它们算成换 GPUI 的理由。

| 问题 | 根因 | 类别 | GPUI 能自动解决吗 | Tauri 版能修吗 | 新外壳的原则 |
|---|---|---|---|---|---|
| 常驻内存大 | 浏览器、显卡、渲染多个进程 | WebView 限制 | 能，前提是 WebView 整组退出 | 只能小幅降 | 常驻窗口不用 WebView |
| 每多一个窗口就多一份渲染进程 | 每个窗口各跑一套前端 | WebView 限制 + 我们的设计 | 大部分能，一个进程管多个窗口 | 部分：闲置销毁已做 | 低频窗口用完销毁 |
| [首次展开卡顿](../../investigations/performance/expansion-performance.md)（最长停顿约 190 毫秒） | 展开时宽高、圆角、阴影、模糊一起变，每帧重画 | WebView 限制 + 我们的设计 | **不能保证**。同样的做法在 GPUI 里也要每帧重画 | 能减轻：减少模糊和阴影动画，去掉重复的窗口操作 | 内容先按最终尺寸排好，只动外形和透明度 |
| [开合时文字抖动](../../investigations/performance/island-jitter.md) | 缩放和宽高同时变，像素取整来回跳 | 我们的设计 | 不能，像素取整哪里都有 | **能，主要部分已修** | 位置统一对齐到物理像素 |
| [高频事件让内存上涨](../../investigations/performance/emit-frequency-audit.md) | Tauri 发事件靠往页面里执行脚本，会泄漏 | WebView / Tauri 限制 | 能，同进程直接传数据 | 已减到很小 | 数据变了才发 |
| [启动时功能偶尔缺失](../../investigations/performance/startup-races.md) | 窗口先于服务启动，页面抢先调用 | 我们的设计 | 不能 | **能，多数已修** | 服务就绪后才开窗，没就绪要有明确状态 |
| 岛关不掉，关了别的功能就停 | 后台协调代码挂在岛的页面里 | 我们的设计 | 不能 | **能**（PRD M1.3） | 界面只显示和发指令，不养后台 |
| 设置有两份，互相同步 | 主存储在 `localStorage` | 我们的设计 | 逼着改，但不会自动好 | **能** | 内核是唯一的主人 |
| 点击穿透靠后台线程盯鼠标 | 只能整个窗口开或关穿透 | 系统和窗口的限制 | **不能**，GPUI 没有这个功能 | Windows 上或许能改成按区域判断（未核实） | 能用系统的按区域判断就不轮询 |
| 隐藏后仍在重画 | 页面不知道自己不可见 | WebView 限制 | 大部分能，没变化就不画 | 已修 | 闲置时零重画，写进测试 |
| AI 会话、消息、设置页本身复杂 | 功能多、状态多 | 业务复杂 | 不能 | 只能靠重新设计 | 先定页面数据，再画界面 |

### GPUI 新带来的问题

| 问题 | 现状 | 状态 |
|---|---|---|
| 中文输入法 | Mac 上不抢焦点的面板里，中文组字会失败，先初始化应用对象可绕过（[#134](https://github.com/zed-industries/gpui/issues/134)，在 0.2.2 上报的）；Windows 失焦时取消不了组字（[#218](https://github.com/zed-industries/gpui/issues/218)）。**岛恰好就是这种面板** | 已核实有 issue，0.3.0 上未测 |
| 富文本 | gpui-kit 有 Markdown 和简单 HTML 渲染。AI 会话里的混排、选中复制、邮件 HTML 到不了现在的水平（推断） | 部分核实 |
| 无障碍 | 已接入通用的无障碍库，但读屏软件读不到可编辑文本的内容和选区（[#274](https://github.com/zed-industries/gpui/issues/274)） | 已核实 |
| 编译 | 仓库锁定的依赖有 683 个包，要 Rust 1.100，本机是 1.99.1。编译多久没测；界面改动不能像现在这样热更新（推断） | 部分核实 |
| 接口稳定 | 1.0 之前，官方写明会有不兼容改动；已有 gpui-ce、gpui-fast 两个分叉 | 已核实 |
| 点击穿透 | 源码里没有。能拿到系统窗口句柄自己补，但 Windows 上的坑不少（[别人的踩坑记录](https://gist.github.com/welkinty/8a3ba37d618e9f0905ad56b4923741d1)） | 已核实 |
| Windows 不抢焦点 | 弹出窗口没有设「不激活」标志，要自己加 | 已核实 |
| Windows 透明窗口 | 会叠一层系统强调色（[#172](https://github.com/zed-industries/gpui/issues/172)，未解决） | 已核实 |
| 关窗后显存不还 | Windows 上每个窗口约 11 MB，要等别的窗口重画才释放（[#392](https://github.com/zed-industries/gpui/issues/392)，未解决） | 已核实 |
| Mac 偶发卡住 | 主线程每帧停约 1 秒，直到动鼠标（[#233](https://github.com/zed-industries/gpui/issues/233)，未解决） | 已核实有 issue |
| 托盘、全局快捷键 | 没有，要搬浮屿现有的实现 | 已核实 |
| 回归测试 | 现有两百多个回归页是截浏览器的图，对 GPUI 全部无效 | 推断 |

## 问题 4：「万物皆插件」还剩多少

### 分级

| 级别 | 现在 | GPUI 外壳 | 说明 |
|---|---|---|---|
| 后台服务（取数据、定时、发通知、AI 代理） | 支持 | **完全保留** | 跑在 Node 宿主里，和谁画界面无关 |
| 新增界面（收起条、岛上页面、设置分节） | 支持，写 React 和 CSS | **保留，但要改写** | 改用浮屿提供的组件，不能随便写 HTML 和 CSS |
| 替换内置界面 | 支持 | **只能替换开了口的地方** | Rust 界面编译后改不了，要逐个留插槽 |
| 完全自绘（图表、逐帧动画、特殊排版） | 支持 | **岛上不行** | 给几个现成的图表组件；其余在单独的 WebView 窗口里打开 |

### 推荐做法

基准方案不变，没有找到更好的：**插件在 Node 里照常写 React，渲染器不输出网页，而是输出一棵「界面描述」，外壳按描述画。** [Raycast 1.x 和 Vicinae 都是这条路](../plugin/native-plugin-architecture.md)。

新发现是**浮屿已经有两套描述协议，不用从零设计**：

- [命令视图](../../architecture/plugins/command-views.md)：列表、网格、详情、表单四种，插件只给数据，岛来画。
- [手机卡片](../../architecture/plugins/mobile-surface.md)：第三方插件上手机用的通用卡片，同样不执行插件的界面代码。

建议把它们扩成一套通用组件，补上文字、图标、按钮、进度环、折线图、行列布局。三条硬规则：

1. 输入框由外壳自己管，插件只收到结果。不然每个字都跑一趟 Node，中文组字会断。
2. 动画只写「从哪到哪、用哪条曲线」，由外壳执行，不逐帧传。
3. 描述带版本号，不认识的组件显示占位，不报错。

没选的两个：

- **[GPUIX](https://github.com/remorses/gpuix)**（现成的 React + GPUI）：一个渲染器只能管一个窗口，锁在旧版 GPUI，没有置顶和穿透选项。可以参考，不能直接用（已核实）。
- **gpui-shell**（组件库自带的脚本扩展）：用的是另一个 JS 引擎，没有 Node，现有插件和服务跑不了；自称还是早期接口（已核实）。

### 抽查官方插件

26 个官方插件，共约 5.9 万行，没有一个用 canvas 或 iframe（已核实）。

| 难度 | 插件 | 要做什么 |
|---|---|---|
| 不用改 | bookmarks、ecdict、window-snap | 没有界面 |
| 只改设置分节 | now-playing 等 | B 档不用改，因为设置仍用 WebView |
| 用描述组件重写界面 | todo-ring（圆环）、countdown、world-clock、calculator、github-issues、alarm、weather（5,491 行，但多是卡片和图标） | 有进度环和图标组件就够 |
| 难 | stock（悬停图表、自制菜单）、system-monitor（实时曲线） | 要专门的图表组件，交互会缩水 |
| 岛上做不了 | teleprompter（逐帧滚动的独立窗口） | 留在 WebView 窗口 |

### 同一个插件能不能同时支持两个外壳

**能，条件是界面用描述组件写。** 在 Tauri 版，这些组件画成网页；在 GPUI 版，画成原生控件。插件只有一份代码。

- 已有插件不改也能继续跑在 Tauri 版。
- 在 GPUI 版，没改的插件后台照常工作，界面改在 WebView 窗口里打开。
- GPUI 外壳可以和现有窗口一样直连插件宿主，只要把它加进允许的来源（推断）。

**这套组件不做 GPUI 也值得**：一份代码就能同时上岛、桌面组件和手机。

## 3–5 天原型：先测最可能推翻方案的

原则：原型放在仓库外的临时目录，不碰主仓库，不碰 `~/.fuyu`。Windows 和 Mac 都测，先 Windows，因为内存收益和风险都主要在那边。

### 顺序和通过标准

| 天 | 测什么 | 怎么测 | 通过标准 | 不通过怎么办 |
|---|---|---|---|---|
| 1 | **内存下限** | 透明窗口 820×460，画胶囊、中文字、20 个图标，收起不动 10 分钟。和同一台机器的正式版用同一种量法，全部进程加显存一起算 | Windows ≤ 120 MB，Mac ≤ 90 MB | 超过 180 MB 停掉 B，只看 B′ |
| 1 | **WebView 能不能整组退出** | 在 Tauri 正式版里销毁全部 WebView 窗口，看 WebView2 进程是否归零；再开一个剪贴板窗口看回来多少 | 归零；回来的数接近 150–220 MB | 退不干净就必须拆成两个进程，重测 |
| 1–2 | 透明、置顶、不抢焦点 | 在别的程序里打字时反复开合岛；全屏应用上也试 | 100 次开合，焦点一次不丢；没有边框、黑底、强调色 | 自己改窗口样式；仍不行就停掉 B |
| 2 | 按形状穿透 | 点胶囊有反应，点周围透明处落到下面的程序；测不同缩放 | 误差不超过 1 个像素点；闲置处理器占用接近 0 | 退回现在的轮询做法，记下代价 |
| 2 | 刘海贴合（Mac） | 有刘海和没刘海的屏各一次，切换桌面、进出全屏 | 和现在的岛位置一致，切桌面不跟着滑走 | 补系统窗口设置；超过半天就记为风险 |
| 3 | 多显示器缩放 | 100% 和 150% 两块屏之间搬动，拔插一次 | 位置、大小、清晰度都对 | 自己按屏幕换算坐标；仍不行就停 |
| 3 | 开合动画 | 560 毫秒开合 100 次，录每帧耗时；和 Tauri 版同机对比 | 95% 的帧不超过一个刷新周期，首次展开没有超过 50 毫秒的停顿，而且明显好于 Tauri 版 | 没有明显更好，「更像原生」这条理由就不成立 |
| 4 | **中文输入** | 在不抢焦点的岛里用微软拼音、系统拼音各输入一段，测候选框位置、切换程序、撤销组字 | 不丢字，候选框贴着光标 | 试绕过办法；不行则输入框改为临时激活窗口；再不行停掉 B |
| 4 | 插件界面 | Node 里用 React 输出描述，GPUI 画一个圆环和一个 200 行的列表，点击回传 | 点击到画面更新不超过 50 毫秒；插件崩溃不影响岛 | 缩小到只支持列表、卡片等固定模板 |
| 5 | **B′ 对照** | 原生胶囊 + 现有 WebView 展开，分别测保温和销毁后的首次展开 | 保温时看不出接缝；销毁后首次展开不超过 300 毫秒 | 太慢就延长保温时间，重算省下多少 |
| 5 | 同条件内存对比 | 两版同一台机器，同样内容，收起 10 分钟、展开、再收起 10 分钟，各 3 次取中位数 | 按拍板后的剪贴板方案算，**净省至少 150 MB** | 低于 150 MB 就不立项 |

B′ 的 300 毫秒可能达不到：现在主岛从进程启动到显示要约 724 毫秒，其中从页面脚本开始到首帧约 130 毫秒（[启动实测](../../investigations/performance/startup-profile.md)）。单独重建一个窗口要多久没有数据。

### 看完结果怎么选

- 内存、焦点、中文输入三项都过，且 B 的动画明显更好 → 进入第二轮，做 B 的完整架构。
- 内存过了，但输入或动画没过，而 B′ 过了 → 做 B′。
- 都没过 → 停在 A，内核剥离照做。半年后或 GPUI 到 1.0 时再看。

## 需要你拍板的问题

| # | 问题 | 推荐答案 |
|---|---|---|
| 1 | 同意「A + 内核剥离，B 和 B′ 先做原型，不做 C 和 D」吗 | **同意** |
| 2 | Win+V 秒开和省内存冲突时怎么办 | **剪贴板窗口以后也用原生画，排在岛后面**；原型期间不动现在的预热。若坚持一直用 WebView 预热，B 的收益少一大半 |
| 3 | 净省多少才值得做 | **Windows 至少 150 MB**，低于这个数不立项 |
| 4 | 岛上能不能不再支持任意网页写的插件页 | **可以**：岛上只画描述组件，其余在单独窗口打开；Tauri 版不受影响 |
| 5 | 要不要改 PRD 的「不重写现有灵动岛」 | **现在不改**，原型过了再改 |
| 6 | M1.3（后台逻辑搬出岛窗口）要不要不等原型，现在就立项 | **要**，它不依赖 GPUI，是 B、B′ 和「可以关掉岛」的共同前提 |

## 没有核实的事

- GPUI 0.3.0 在我们场景下的真实内存、帧率、中文输入，全部没测。
- Discord 的 290 MB 只有二手报道，原始报道页面没能读到。
- 工作量都是估计，没有按多会话并行折算。
- Rust 模块分类里只有 15 个读过关键文件，其余按统计推断。
- notchling 和 codenotch-windows 只读了源码，没有运行，内存和输入法表现都不知道。原型开工前值得先装上测一遍，比自己写快。

## 来源

网络资料均为 2026-12-12 查询。

- GPUI：[仓库](https://github.com/zed-industries/gpui)（Apache-2.0，约 5,700 星；窗口、事件循环结论来自 commit `5a8fc77` 的源码）、[独立公告](https://zed.dev/blog/gpui-own-repository)、[crates.io](https://crates.io/crates/gpui)，issue [#13](https://github.com/zed-industries/gpui/issues/13)、[#134](https://github.com/zed-industries/gpui/issues/134)、[#172](https://github.com/zed-industries/gpui/issues/172)、[#218](https://github.com/zed-industries/gpui/issues/218)、[#233](https://github.com/zed-industries/gpui/issues/233)、[#274](https://github.com/zed-industries/gpui/issues/274)、[#392](https://github.com/zed-industries/gpui/issues/392)
- 组件库 gpui-kit，含 gpui-component、gpui-shell、gpui-webview：[仓库](https://github.com/longbridge/gpui-kit)（Apache-2.0，约 2.2 万星，0.13.0 于 2026-12-07 发布，几乎每周一版），issue [#3858](https://github.com/longbridge/gpui-kit/issues/3858)、[#3863](https://github.com/longbridge/gpui-kit/issues/3863)、[#3946](https://github.com/longbridge/gpui-kit/issues/3946)，[悬浮窗讨论](https://github.com/longbridge/gpui-kit/discussions/4220)和[踩坑记录](https://gist.github.com/welkinty/8a3ba37d618e9f0905ad56b4923741d1)（只适配 Windows）
- GPUIX：[仓库](https://github.com/remorses/gpuix)（Apache-2.0，约 3,100 星，0.11.0 于 2026-10-20 发布，最近提交 2026-11-28）
- 分叉：[gpui-ce](https://github.com/gpui-ce/gpui-ce)、[gpui-fast](https://github.com/longbridge/gpui-fast)
- 案例：[OpenTaskbar](https://github.com/alztrk/OpenTaskbar)（MIT，约 700 星；读了源码，commit `15e989c`）；Discord 的[报道一](https://shiftdelete.net/en/discord-rust)、[报道二](https://mlq.ai/news/discord-is-rebuilding-its-desktop-app-in-rust-to-cut-memory-use/)；[Better Stack 的小程序对比](https://betterstack.com/community/guides/scaling-nodejs/gpui-rust-desktop-rendering/)（闲置 GPUI 88 MB、Tauri 142 MB，没写测试系统，没拿来计算）
- 本仓库：[内存优化计划](../../investigations/performance/memory-optimization-plan.md)、[显卡进程内存](../../investigations/performance/gpu-process-memory.md)、[内存与性能](memory-and-performance.md)、[Mac 内存](../../investigations/macos/macos-memory.md)、[Mac 窗口](../macos/macos-tauri-window.md)、[多外壳架构](../plugin/native-bridge-and-multishell-architecture.md)、[第 3 版插件](../../architecture/plugins/v3-everything-plugin.md)。Rust 和插件的统计是 2026-12-12 在 `9fc5d56ed` 上做的只读测量
