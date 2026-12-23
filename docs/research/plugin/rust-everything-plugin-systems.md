# 纯 Rust 的「万物皆插件」：别人怎么做，浮屿怎么选

> 日期：2026-12-23。问题：浮屿下一代要完全用 Rust 写，不要 Node，也不要「Rust 加 Node」的混合结构，插件系统该怎么做。范围：九路并行，查了运行时、原生代码、内核模型、真实应用、界面、安全、作者体验、版本兼容、改写先例；读的是当天的官方文档、源码、公告、问题单和 crates.io。关键结论另外挑了 41 条重新核实：28 条成立，13 条改正后写进来，没有整条推翻的。我们自己的实测见[小样报告](../../investigations/plugins/rust-plugin-kernel-spike.md)，方案见[第 4 版方案](../../architecture/plugins/v4-rust-plugins.md)。
>
> 标注：没有特别说明的，是读过一手来源的；「自述」指项目自己公布、我们没有复测；「推断」是由前两者推出来的。

几个词先说明：

- **WebAssembly（WASM）**：一种通用的字节码。插件编成它以后，关在自己的内存里跑，主程序不给的东西碰不到。文中叫**沙箱插件**。
- **运行时**：跑 WASM 的引擎。**Wasmtime** 先编成本机代码再跑，用的人最多；**wasmi** 直接解释执行，小得多。两个都是 Rust 写的。
- **组件模型**：Wasmtime 支持的一套附加规范，让两边直接传带类型的数据。
- **原生插件**：编进主程序的 Rust 代码。
- **契约**：一个服务的名字、版本、方法和数据格式。

## 结论

1. **能做，而且比 Node 省。** 沙箱插件加一个很小的内核，30 个小样插件 19 MB，真实的会更大；现在的 Node 宿主 65–80 MB。但 Node 只占浮屿现在总内存的一成多，省内存的大头在换掉 WebView。
2. **第三方插件只有 WASM 一条路走得通。** 动态库没有稳定的二进制接口，Windows 还会拦没签名的库；每个插件一个进程同样被拦；纯 Rust 的脚本引擎各有硬伤。
3. **运行时先用 wasmi，沙箱单独放一个进程。** Wasmtime 今年发了 94 条安全公告，7 条严重，有 5 条在默认配置、常用平台上就能中招，Mac 上还要开危险授权。wasmi 慢几倍，但这些麻烦都没有。引擎总会有漏洞，所以不管用哪个，都和岛分开。
4. **内置功能用原生代码，但走同一份契约。** 「内置也全部做成 WASM」只有终端程序 Zellij 做到了，图形界面里没有成熟先例。
5. **界面由插件给数据、主程序来画。** 今年下半年冒出一批 GPUI 加 WASM 的项目，做法高度一致：界面树用 JSON 传，主程序求差、画、管输入。
6. **接口要小，数据要自描述。** WASM 的类型接口加一个字段就算不兼容；把所有东西写死在类型里的项目，后来都改了。
7. **没有现成的内核能直接拿来用。** 最接近的 rutis 九成八的提交出自一人，还在 0.x，常有不兼容改动。自己写，参考它的规则。
8. **最大的代价在作者那边。** 只收 Rust 插件，第三方作者会变少；现有 34 个插件都要重写。

## 插件代码放在哪跑

| 路线 | 能在运行时装卸 | 出错会不会连累主程序 | 主要障碍 | 谁在用 | 结论 |
|---|---|---|---|---|---|
| 编进主程序 | 能启停，不能单独更新 | 会 | 要跟着主程序发版 | Bevy、Zed、Nushell 的内置部分 | **内置功能用它** |
| 动态库（DLL、dylib） | 能装，卸不干净 | 会 | 见下 | zenoh、Polars、音频插件 CLAP | 不用 |
| WASM | 能 | 不会；运行时自己的漏洞除外 | 能力全靠主程序提供 | Zed、Zellij、Lapce、moon、SWC、Typst | **之后装的插件都用它** |
| 每个插件一个进程 | 能 | 不会 | Windows 拦没签名的程序；每个平台各编一份 | Nushell、COSMIC 小程序 | 不用 |
| 纯 Rust 脚本引擎 | 能 | 看引擎 | 见「作者门槛」 | Helix（在做） | 以后再看 |

**动态库为什么不行：**

- Rust 没有稳定的二进制接口。插件和主程序要用同一个编译器版本、同一套依赖编。两个相关提案（[crabi](https://github.com/rust-lang/rust/issues/111423)、[RFC 3435](https://github.com/rust-lang/rust/issues/139939)）都没稳定。
- 补救用的库也靠不住：[abi_stable](https://github.com/rodrimati1992/abi_stable_crates) 停在 2023 年 10 月。
- Bevy 用过又[拿掉了](https://github.com/bevyengine/bevy/issues/11969)，理由是不安全。
- 生产里用动态库的项目，没有一个是把 Rust 接口直接开放给第三方的：CLAP 和 Polars 走 C 接口，zenoh 要求编译器和版本完全一致。

**Windows 会拦没签名的原生代码。** 开着「智能应用控制」的 Windows 11 会拦没有签名、也没有信誉的 DLL 和程序；没开的机器不受影响。音频软件商 Steinberg 今年 12 月[发公告](https://forums.steinberg.net/t/windows-11-smart-app-control-blocks-unsigned-vst-3-plug-ins-please-sign-all-your-windows-binaries/1047801)，说碰到的人越来越多，而且今天能加载的明天可能就不行，请作者给每个文件签名。WASM 文件是数据，不受影响（推断）。

**内置插件用显式列表登记。** 自动收集登记项的库（`inventory`、`linkme`）有一个坑：代码包只写在依赖里、没被引用时，[登记会悄悄消失](https://github.com/dtolnay/inventory/issues/7)。Zed 的做法是在主函数里逐个调用约一百个初始化函数，只有设置项这类小条目才用自动收集。

## Wasmtime 现在的状态

| 项 | 现状（2026-12-23） |
|---|---|
| 版本 | 52.0.1。每月一个大版本，每个大版本都可能改接口 |
| 长期支持版 | 48，2026-08-20 发布，支持 24 个月 |
| 平台 | Windows x64 是第一级；Mac（Apple 芯片）第二级；Windows on ARM 第三级，文档写着不能用于生产 |
| 异步 | WASI 0.3 今年 6 月发布，Wasmtime 46 起默认打开；10 月这部分出过一次严重漏洞 |
| 限制插件 | 能限内存，能按时间片打断；管不住「卡在主程序的函数里」 |
| 互相调用 | 「A 调 B、B 又调回 A」在 48 上会被直接中止，在 52 上允许，两个版本行为不同 |
| 更新后 | 预编译产物要重新生成：52 起连补丁号都要一致 |
| 补丁 | 48 这条线四个月出了 12 个补丁版，要跟得上 |

**安全公告是这次最大的意外。** 2025 年全年 4 条，都是低危；2026 年到 12 月 22 日 [94 条](https://github.com/bytecodealliance/wasmtime/security/advisories)：严重 7、高危 7、中危 51、低危 29。一部分原因是维护团队[开始用大模型找漏洞](https://bytecodealliance.org/articles/wasmtime-security-advisories)。对设计有影响的几点：

- **约六成（57 条）出在组件模型和自带的文件、网络接口上**，这是按标题归的类。只用最核心的部分，再关掉用不到的功能，剩十几条和我们有关。
- **但最严重的躲不掉。** 7 条严重的里，5 条出在它的编译器，默认配置、x64 或 ARM64 上就能中招。所以沙箱不能是唯一的防线。换成它自带的解释器 Pulley 也没用：字节码同样由这个编译器产出。
- 自带的文件接口今年被完整绕过 3 次，[一次只影响 Windows](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-f2pq-268w-886c)（给了任意一个目录，就能碰到所有盘），另两次影响 Mac。所以不用它，自己提供文件服务。
- 还有几十条是让运行时自己崩溃。放在主进程里，岛会一起没。

**Mac 要多一步。** 公证必须开加固运行时，这时 Wasmtime 会被系统直接杀掉，除非程序带 `allow-unsigned-executable-memory` 授权。我们自己测过，另有五个互不相干的项目报告了同样的结果。Zed 给主程序开了这个授权；我们选择只给插件进程开。

## 选哪个运行时

一开始以为非 Wasmtime 不可，因为只有它支持组件模型。后来发现组件模型正好不该用（加一个字段就不兼容，见「契约和版本」），接口可以缩到两个函数。这样一来，哪家都能跑，就要重新比：

| 运行时 | 情况 | 结论 |
|---|---|---|
| wasmi 2.0 | 解释执行，小，不要额外授权，不用编译。近八成提交出自一人；历史上 3 条公告，2 条能写坏内存。Zellij 今年 3 月从 Wasmtime [换到了它](https://github.com/zellij-org/zellij/pull/4449)，Typst 也用它。Zellij 换过去后有几位用户[报告闲置时占满一个核](https://github.com/zellij-org/zellij/issues/5291)，维护者复现不了；我们的小样闲置不用 CPU，但要一直盯着 | **先用它** |
| Wasmtime 52 | 我们测下来快 3–8 倍，有长期支持版；公告多，Mac 要危险授权，要编译和缓存 | 备着，能随时换 |
| Extism 1.42 | 上手最快；底下还是 Wasmtime，今年的提交基本只是跟着升级 | 不用 |
| Wasmer、WAMR、WasmEdge | 要么不是 Rust 写的，要么今年也有一批公告 | 不用 |

我们用同一份插件文件在前两个上各跑了一遍，数字见[小样报告](../../investigations/plugins/rust-plugin-kernel-spike.md)。

## 真实的 Rust 程序怎么做

| 项目 | 做法 | 值得学的 | 踩过的坑 |
|---|---|---|---|
| [Zed](https://github.com/zed-industries/zed) | WASM 组件，约 1600 个扩展 | 一个主程序同时支持约 10 个历史接口版本 | **至今不能加界面**，官方说在路线图上，但近期不会做；权限默认全放行；没限内存，死循环也不停 |
| [Zellij](https://github.com/zellij-org/zellij) | 标签栏、状态栏、会话管理器本身就是 WASM 插件，用户能整个换掉 | 最接近「万物皆插件」；让一个实例服务多个位置、合并内置插件等几项一起，闲置内存从 38 MB 降到 15 MB | 换过两次运行时；出错后接着用坏掉的实例，进程最后崩溃 |
| [Mandara](https://github.com/theHamdiz/mandara) | GPUI 加 Wasmtime 的桌面外壳，10 月底才建 | 和我们最像：内置直接用 GPUI 画，第三方给控件树加画布 | 只有 Linux 和 FreeBSD；第三方不能替换内置 |
| [embedded_gpui](https://github.com/zed-industries/embedded_gpui) | Zed 官方的实验：把整个 GPUI 程序编进插件，主程序重放画面 | 画面不进插件，界面线程不等插件 | 不能输入中文；插件约 6 MB；依赖 GPUI 的一个分支 |
| [Nushell](https://www.nushell.sh/book/plugins.html) | 每个插件一个进程 | 握手时互报版本和特性；闲置自动退出 | 每次升级，旧插件全部失效 |
| [SWC](https://swc.rs/docs/plugin/ecmascript/compatibility) | WASM | — | 数据格式绑死内存布局，语法树一改旧插件就失效，作者经常要跟着更新；去年 11 月换成自描述格式 |
| [Helix](https://github.com/helix-editor/helix/pull/8675) | 选了脚本语言 Steel，三年还没合入 | — | 试过三次 WASM 都没走通 |
| [wasmCloud](https://wasmcloud.com/docs/recipes/plugin-or-service) | 原生插件和 WASM 插件对外是同一套接口 | 调用方分不出对面是哪种；提供者重启后自动接上 | 很新 |

**有没有人完整做到「内置和第三方同一套、第三方能加图形界面、不用网页也不用 JS」？** 成熟的跨平台桌面程序里没有找到。各缺一块：Zellij 是字符界面，Mandara 不能替换内置，COSMIC 的小程序只在 Linux，微软的命令面板是 C#。

**多个项目各自验证过的做法**：界面当数据传；旧接口只加不改；一个实例服务多个位置；默认拒绝，由主程序把关；出错就重开实例。

## 内核该有哪些概念

| 参考 | 借什么 | 不借什么 |
|---|---|---|
| [Cordis](https://github.com/cordiverse/cordis)（现在用的） | 依赖声明、副作用可撤销 | 换提供者就重启所有使用者；4.0 至今没有正式版 |
| [rutis](https://github.com/arcships/rutis)（Rust 写的同类） | 清理严格倒序；能说出卡在哪个清理；按类型和按名字同时登记 | 直接依赖它 |
| OSGi（Java，二十多年） | 按优先级选提供者；要求检测依赖成环；加方法对使用者兼容、对提供者不兼容 | 服务随时变动、由使用者自己处理的那一套 |
| IntelliJ | 登记项都挂在插件名下，不能挂在全局 | 卸不掉就要求重启 |
| Fuchsia | 没有声明就拿不到能力 | 逐级转交，太重 |
| Bevy | — | 插件只能在启动时加，不能卸 |

三点影响设计：

- **换提供者时，使用者要不要重启？** Cordis 的作者在[论文](https://arxiv.org/abs/2608.25512)里把两种做法讲得很清楚：直接绑定，换的时候使用者全部重来；经过一个中间人，使用者不受影响。岛上重启一个功能会闪，所以选中间人。
- **Rust 的异步析构还没稳定**（[#126482](https://github.com/rust-lang/rust/issues/126482)），不能指望对象销毁时自动做异步清理。清理要写成一次明确的「关闭」。
- **同进程里的原生插件杀不掉。** 它卡住了只能提示重启；沙箱插件可以直接扔掉。

## 界面怎么交给插件

可以给到四个层次：

| 层次 | 插件给什么 | 先例 | 能做到 | 做不到 |
|---|---|---|---|---|
| 数据 | 命令、菜单项、状态、设置项 | VS Code、WEEP | 插件没启动也能显示 | 自己的版面 |
| 控件和版面 | 一棵界面树 | Raycast、torchsnap、zinc、sunbird | 列表、表单、卡片、图表 | 没提供的控件 |
| 画布 | 一串绘图指令 | Android 的 Remote Compose、aedicule | 自绘图形、小动画 | 着色器、模糊 |
| 像素 | 每帧一张图 | 游戏引擎 | 什么都行 | 省电、清晰缩放、读屏 |

- **树用 JSON 传，不用 WASM 的类型接口。** [torchsnap](https://github.com/jakobwesthoff/torchsnap) 发现 Wasmtime 会精确比较类型，控件多一种，旧插件就加载不了，所以界面树不用类型接口，11 月改成了 JSON；[zinc](https://github.com/ABorakati/zinc) 发现用类型接口描述界面，插件编译要十几分钟，换 JSON 后几十秒。
- **每次发整棵树就行。** [GPUIX](https://github.com/remorses/gpuix) 自述，换二进制编码只快四分之一，真正有用的是直接解码成类型。我们测 500 个节点解码加求差 0.23 毫秒。
- **用了 JSON 也不会自动兼容。** 遇到不认识的控件怎么办要自己定；torchsnap 是整棵拒绝，等于没兼容。
- **输入框必须归主程序。** 中文输入法随时会同步问光标在哪，跨进程回答来不及。
- **动画也归主程序。** 插件只说从哪到哪、用什么曲线。Android 的 Remote Compose 就是这样，插件不参与每一帧。
- **主程序保留上一帧。** 插件慢了，画面不等它。
- GPUI 本身没有「按数据建界面」的现成接口，这一层要自己写。longbridge 的 [gpui-shell](https://github.com/longbridge/gpui-kit/blob/main/docs/gpui-shell.md) 做法相近，但用的是 QuickJS，而且那部分代码不对外开放。

## 契约和版本

| 改动 | WASM 类型接口 | 自描述数据（JSON 等） |
|---|---|---|
| 数据加一个可选字段 | 不兼容 | 兼容 |
| 枚举加一种 | 不兼容 | 兼容，前提是两边留了「不认识的」这一支 |
| 主程序提供的接口加一个函数 | 兼容 | 兼容 |

- 换过路线的项目方向一致：SWC 从绑死内存布局换到自描述格式，Zellij 从没有约束的 JSON 换到带编号的格式，没有往回换的。
- 所以业务数据走自描述格式。类型接口最多留一个很小的外壳，方案定稿时连它也不用了。
- **给服务加方法，对使用者兼容，对替换它的人不兼容。** [OSGi 的版本规则](https://docs.osgi.org/whitepaper/semantic-versioning/060-importer-policy.html)二十年前就写了这一条。「第三方替换内置服务」正好会踩上：内置加了新方法，替代品就缺一块。
- 打包工具变了：`cargo-component` 已归档，现在直接用 `cargo build --target wasm32-wasip2`；包注册表 warg 也归档了，转向 OCI。

## 安全

- **WASM 的导入表就是能力清单**：插件想调什么，编译产物里写得清清楚楚，比审 JS 源码可靠。
- **授权框弹多了没用。** Android 的研究里同意率约八成半。所以大部分权限在安装时一次说清，只有危险的几种在第一次用时问。
- **编译 Rust 插件等于执行别人的代码**：构建脚本和过程宏在编译时就会跑。今年 8 月 crates.io 的 [arrayref 事件](https://blog.rust-lang.org/2026/08/20/supply-chain-attack-on-arrayref/)就是把恶意代码藏在构建脚本里。市场的构建机器要当成在跑恶意代码来设计，签名放到另一台。
- **预编译产物不能收别人的**：加载它等于执行任意代码。市场只发 `.wasm`，用户电脑上自己编。
- **密钥不给插件**：插件写占位符，主程序发请求时才换成真的，并且绑定目标网址。好几家沙箱产品都这样做。

## 作者门槛

**只收 Rust 插件，作者会少。** 各家插件市场的规模（2026-12-23 查）：

| 市场 | 写什么 | 数量 |
|---|---|---|
| VS Code | TypeScript | 约 16.4 万 |
| Obsidian | TypeScript | 约 1.2 万 |
| Raycast | TypeScript | 约 3900 |
| Zed | Rust，或者只写配置 | 约 1600；抽查的 1463 个里带代码的 509 个，出自 442 位作者 |
| Lapce | Rust | 112，今年还在更新的很少 |

Raycast 一开始用裸的 JS 引擎，后来因为作者要整个 npm 生态才改成 Node。浮屿选纯 Rust，就是接受作者少这个代价，用别的办法补：

- **开发工具要短。** 改一行到重新编好，我们测下来 1.6 秒。旧的专用工具已经不需要，装好 Rust 加一个编译目标就行。
- **能不写代码的就不写。** 逐个看了仓库里的 28 个官方插件（25 个已上架，3 个还没）：约 5 个（18%）只靠「清单、模板、联网、定时」就能完整做出来，另有 6 个能做出简化版。
- **AI 写。** 现有评测互相矛盾，而且测的都是给大仓库修 bug，不能说明照模板写小插件行不行，要自己试。

**哪些常用库在沙箱里能用：**

| 能用 | 不能用或不好用 |
|---|---|
| serde、chrono、纯计算的库 | reqwest（两个支持请求都还没合）、rusqlite、tokio 的网络部分、起线程 |

所以联网、数据库、文件、定时都由主程序提供，不让作者自己带。

**低门槛的脚本语言这一版不做。** 要求纯 Rust 实现、能限时间和内存，查了十来个：

| 引擎 | 卡在哪 |
|---|---|
| Boa（JavaScript） | 自称实验性；没有内存上限，打断功能没合入 |
| Rhai | 能限步数，内存只能逐项限；语言是自创的 |
| Rune | 两样都能限；还没到 1.0，语言是自创的 |
| Luau（经 mlua） | 最成熟，但底层是 C++，不合要求 |
| luna-core（Lua） | 两样都能限；一个人写了半年，19 颗星 |

以后要做的话，把解释器本身编成一个沙箱插件最省事：脚本只是它的数据，限时限内存都现成。但在 wasmi 上等于解释两层，会很慢，要先测。

## 改写先例和工程组织

**最像我们的是 GitHub Copilot 的运行时**，今年刚从 Node 换成 Rust。[他们的总结](https://github.blog/ai-and-ml/generative-ai/migrating-the-github-copilot-runtime-to-rust-using-copilot/)里对我们有用的：

| 项 | 他们的做法和结果 |
|---|---|
| 为什么 | 目标是离开 Node：每个客户端至少占约 100 MB，还多一个要看管的进程 |
| 怎么换 | 在主干上逐个组件换：同一个改动里加 Rust、删 TypeScript，留一层薄桥。不开长期分支，也不让两份并存 |
| 多久 | 约 43 万行 TypeScript，128 个改动，14.5 周；期间照常发了 135 个版本 |
| 顺序 | 先搭架子，再拿 3 个没副作用的小函数走通全流程，然后从叶子往里换 |
| 哪里出错 | 每个回归都编译通过了。漏掉的功能几乎都是因为没有端到端测试 |
| 教训 | 先照原样翻译，再重新设计；每次破例都后悔 |

其他几家：

- **OpenAI Codex CLI**：双轨约三个半月后删掉 TypeScript 版。先长成了一个大泥球，后来才补扩展接口，拆出来的 17 个扩展包里有 8 个还直接依赖核心。**教训：契约要在搬功能之前就立好。**
- **Raycast 2.0** 走了反方向：WebView 加 Node 加 Rust 核心，内存从 200–300 MB 涨到 350–450 MB。它有几千个现成的 React 扩展要兼容，我们只有 34 个。
- **打包和检查工具**（Oxlint、Rolldown、Codex CLI）改成 Rust 以后，都又把 JS 插件加了回来，因为用户的插件本来就是 JS。这是选纯 Rust 要认的代价。

**现有内核没有看上去那么难拆。** 28 个模块互相引用成一个环，占内核代码的 89%；但静态分析显示，剪掉 26 条引用环就没了，其中 21 条只涉及 1 个文件。最典型的是「负责装配的代码放在了最底层」。

**编译时间：**

- 契约 crate 要小、少改。改底层 crate 的实现，上层现在还是会全部重编。
- 界面代码在 Mac 上可以用 GPUI 自带的热更新；Windows 上有一个[没修的崩溃](https://github.com/DioxusLabs/dioxus/issues/6099)，先靠重新编译。

## 最有力的反对意见

| 反对 | 有多强 | 我们怎么答 |
|---|---|---|
| 没有人在 Windows 和 Mac 上把这套组合做成过 | 强 | 每一块都有人做成，组合没有。所以先做小样；内核和沙箱在 Windows 上已经跑通，界面和 Mac 还要测 |
| 沙箱引擎不是有一堆漏洞（Wasmtime），就是靠一个人维护（wasmi） | 强 | 放单独进程，不给它文件和网络；接口只有两个函数，同一份插件两家都能跑，能随时换 |
| 只收 Rust，第三方作者会很少 | 强 | 认。第三方现在一共 9 个插件、3 位作者；用「动作」、短的开发循环和 AI 补 |
| 内置能直接用 GPUI 画，第三方不行，算不上真正的「同一套」 | 中 | 服务、接入点、替换规则是同一套，画法不是。能用界面树写的内置功能要用界面树写，不然契约会空转 |
| 25 个官方插件加 33 个内置功能的界面都要重写 | 强 | 界面重写是换 GPUI 就有的，不是插件系统带来的；插件部分约 6 万行 |
| 自己写内核不如用现成的 | 弱 | 原型 570 行就覆盖了主要规则，现成的又都不稳定 |

## 没有核实的

- 这套组合在 Windows 和 Mac 上长期跑的样子。最像的几个项目都是今年下半年才建的，用的人很少。
- 沙箱插件给 GPUI 画布送绘图指令，每帧能放多少，没有找到任何实测。
- 从 26 条引用就能解开内核的环，是用文本扫描数的，动手前要用编译器复核。
- 把几十万行 React 界面改成 GPUI 的公开案例，没有找到。
- Discord 用 GPUI 重写桌面端的一手技术资料没有读到，只有转述。

## 来源

正文里已经带链接的不重复。下面按主题列其余的一手来源，都是 2026-12-23 查的。

- **运行时**：Wasmtime [发布节奏](https://github.com/bytecodealliance/wasmtime/blob/v52.0.1/docs/stability-release.md)、[平台分级](https://github.com/bytecodealliance/wasmtime/blob/v52.0.1/docs/stability-tiers.md)、[安全公告](https://github.com/bytecodealliance/wasmtime/security/advisories)；[WASI 0.3](https://bytecodealliance.org/articles/WASI-0.3)；[Mac 上的可执行内存问题 #11989](https://github.com/bytecodealliance/wasmtime/issues/11989)；[预编译产物绑定版本 #15390](https://github.com/bytecodealliance/wasmtime/pull/15390)；[wasmi 缺组件模型 #897](https://github.com/wasmi-labs/wasmi/issues/897)、[wasmi 的公告](https://github.com/wasmi-labs/wasmi/security/advisories)
- **原生代码**：[不能随便卸载 Rust 动态库 #47974](https://github.com/rust-lang/rust/issues/47974)；[zenoh 的版本核对](https://github.com/eclipse-zenoh/zenoh/blob/main/plugins/zenoh-plugin-trait/src/compatibility.rs)；[CLAP 的版本规则](https://github.com/free-audio/clap/blob/main/include/clap/version.h)；[GPUI 热更新 #65738](https://github.com/zed-industries/zed/pull/65738)
- **内核模型**：[Cordis 的生命周期](https://github.com/cordiverse/cordis/blob/HEAD/docs/guide/advanced/fiber.md)；[rutis 写 Rust 插件](https://github.com/arcships/rutis/blob/main/docs/guide/rust-plugin.en.md)；[OSGi 声明式服务](https://docs.osgi.org/specification/osgi.cmpn/8.1.0/service.component.html)；[IntelliJ 动态插件](https://plugins.jetbrains.com/docs/intellij/dynamic-plugins.html)；[Fuchsia 的能力](https://fuchsia.googlesource.com/fuchsia/+/refs/heads/main/docs/concepts/components/v2/capabilities/README.md)
- **应用先例**：[Zed 的多版本接口](https://github.com/zed-industries/zed/tree/main/crates/extension_host/src/wasm_host)、[界面扩展的讨论 #53403](https://github.com/zed-industries/zed/discussions/53403)；Zellij [换运行时 #4449](https://github.com/zellij-org/zellij/pull/4449)、[降内存 #5662](https://github.com/zellij-org/zellij/pull/5662)、[坏掉的实例 #5374](https://github.com/zellij-org/zellij/issues/5374)、[替换内置插件](https://zellij.dev/documentation/plugin-aliases.html)
- **界面**：[Remote Compose](https://developer.android.com/develop/ui/compose/system/remote-compose)；[Raycast 的扩展接口](https://www.raycast.com/blog/how-raycast-api-extensions-work)；[A2UI](https://github.com/a2ui-project/a2ui/blob/main/specification/v1_0/docs/a2ui_protocol.md)
- **版本兼容**：[WIT 规范](https://github.com/WebAssembly/component-model/blob/main/design/mvp/WIT.md)；[可扩展的枚举和记录 #454](https://github.com/WebAssembly/component-model/issues/454)；[Shopify 的接口版本](https://shopify.dev/docs/api/usage/versioning)
- **安全**：[WASI 的能力模型](https://github.com/WebAssembly/WASI/blob/main/docs/Capabilities.md)；[Android 授权研究](https://www.usenix.org/conference/soups2017/technical-sessions/presentation/bonne)；[Deno 的权限](https://docs.deno.com/runtime/fundamentals/security/)
- **改写**：[Codex CLI 的说明](https://github.com/openai/codex/discussions/1174)；[Raycast 2.0](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast)；[Oxlint 的 JS 插件](https://oxc.rs/blog/2026-03-11-oxlint-js-plugins-alpha)；[Bun 改写](https://bun.com/blog/bun-in-rust)；[Ladybird](https://ladybird.org/posts/adopting-rust/)
