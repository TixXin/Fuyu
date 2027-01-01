---
status: accepted
last_reviewed: 2026-12-30
---

# 新版代码放哪：`src/fuyu/` 的目录结构

> 状态：2026-12-23 定稿，已照这个结构开工。目录和引用规矩仍然有效；「要改的工具和检查」、动工步骤和插件数是动工前写的，现状看代码和[功能拆分表](features.md#做到哪了)。是 [PRD](prd.md) 的一部分。**只看「一眼看懂」就够**，后面是给写代码的人看的。
>
> 2026-12-23 对着 `main` 的 `1493e86c2` 核过。写「实测」的，是在仓库外搭了一棵同样的空目录让 Cargo 1.100.0 解析，或者直接跑了仓库里的判断脚本；没有编译任何东西。

几个词：**包**是 Rust 的代码包（crate）；**工作区**是一组一起编、共用一份锁文件的包；**wasm** 是插件编成的通用字节码；**旧版**是现在的 Tauri 版。

## 一眼看懂

```text
src/
├── desktop/        旧版。一行不动，退役后整个删掉
├── fuyu/           新版，这次新开的
│   ├── app/            主程序：一个空的岛，加一套插件系统
│   ├── sdk/            给写插件的人：契约、开发包、模板
│   └── plugins/        官方插件，一个功能一个文件夹
└── mobile/  website/  video/  bot/      不动
```

要记的是三个文件夹，另有一个小的 `page`（画插件原生页面的小程序，只有它链接 NSH，见 [plugin-native-page](plugin-native-page.md)）：

| 文件夹 | 编成什么 | 许可 | 能引用谁 |
|---|---|---|---|
| `app` | 本机程序：`fuyu.exe`、`Fuyu.app` | AGPL | 自己和 `sdk` |
| `sdk` | 本机和 `.wasm` 都能编，命令行只编本机的 | MIT，单独发到 crates.io | 只有自己 |
| `plugins` | `.wasm`，两个系统同一份 | 默认 AGPL，已经是 MIT 的照旧 | 只有 `sdk`，插件之间也不许 |

**`app` 和 `plugins` 互相看不见，中间只隔着 `sdk`。** 「主程序里没有功能」和「官方插件没有后门」都靠这一条守住。

## 定法

五条都定了。第 1、2、4 条你 2026-12-23 点过头，在 [PRD「你定的」](prd.md#你定的)里分别是第 1 条、第 2 条和第 9 条的 ①。第 5 条到时候要你登录一次。

1. **目录名用 `src/fuyu/`，里面分 `app`、`sdk`、`plugins`。** 旧版退役后不用再搬。比过的名字见[后面](#目录名叫什么)。
2. **「旧版一行不动」只管旧版的产品代码。** 脚本、CI 和规则要改[下面 35 个文件](#要改的工具和检查)，不改，CI 会全绿，其实新版根本没编译；新旧两版编出来的东西会互相覆盖，构建缓存还会拖累旧版。单独一批、最先改，改完给旧版跑一次发版演练。
3. **新写的官方插件用 AGPL**。现在是 MIT 的 28 个里，一对一重写的 19 个照旧 MIT，并进别的插件或主程序的 8 个跟着新家走，另 1 个（设置的聚焦布局）不做。全用 MIT 更方便第三方照抄，但从旧内核搬来的代码里有别人写的，要先问过他们。
4. **「代码不写注释」给 `sdk` 开个口子**，只限公开接口的 `///`：第三方在编辑器里看到的提示、docs.rs 上的文档都靠它。现在给插件作者的 `*.d.mts` 也是这个例外。
5. **crates.io 上的名字，M1 的示例插件一跑通就发 0.1.0。** `fuyu-plugin` 和它依赖的 `sdk` 各包要一起发，不然它自己发不上去。`fuyu-plugin`、`fuyu-api`、`fuyu-view` 这三个名字今天都空着，先到先得，但[官方不许](https://crates.io/policies)只占名字不放东西。第一次要你本人登录来发，以后 CI 自动发。

## 给写代码的人

### 展开

```text
src/fuyu/
├── README.md  AGENTS.md
├── Cargo.toml  Cargo.lock        管 sdk 和 plugins。在这里跑 cargo 碰不到 GPUI，快
│
├── app/                          主程序，自己另一个工作区
│   ├── Cargo.toml  Cargo.lock    GPUI 那约 680 个依赖只在这份锁文件里
│   ├── AGENTS.md                 改主程序才要读的规则
│   ├── fuyu/                     入口：把下面这些拼起来，编出 fuyu.exe
│   ├── kernel/                   插件启停、服务、接入点、订阅、谁当家的名单
│   ├── sandbox/                  插件进程、管道、wasmi
│   ├── system/                   系统能力怎么做，一组一个包：data net machine desktop …
│   ├── kit/                      GPUI 组件、声明表单、颜色、字体、动效，一个组件一个文件夹
│   ├── render/                   把插件交来的界面树接到组件上
│   ├── shell/                    core 岛的规则 · native 窗口的系统活 · ui 画面，开窗也归它 · settings 设置窗口
│   ├── market/                   市场的下载和验签，第一次启动时把插件下齐，装卸和更新插件、主题、字体，主程序自己的更新，安全模式
│   ├── migrate/                  第一次启动时从旧版搬数据，退回时写回去
│   ├── assets/                   应用图标、托盘图标、字体
│   ├── packaging/                安装包：windows mac store，里面没有插件；「默认下哪些插件」的名单也在这
│   └── tests/                    整机测试：空壳、替换、旧插件还能不能跑，加量内存、CPU、启动的那条命令
│
├── sdk/                          全部 MIT
│   ├── api/                      契约的底座：service! 宏、错误、主程序和插件之间的消息
│   ├── view/                     界面树的类型：组件、属性、上限。只有类型，不会画
│   ├── system/                   系统能力的契约，和 app/system 一组对一组
│   ├── contracts/                功能之间的契约，按领域分 12 个包：planner agents media …
│   ├── plugin/                   开发包本体，作者只引这一个；用到哪组能力就开哪个特性
│   ├── libs/                     几个插件共用的普通库：农历、解析代理的会话记录 …
│   ├── relay/                    fuyu relay 和主程序之间的话：本机管道两头、认审批卡、钩子命令的写法
│   ├── cli/                      命令行，单独一个程序，随安装包发：fuyu plugin、fuyu relay、fuyu mcp
│   ├── wasm-opt/                 开发时按需编译的 wasm 体积优化工具，不进安装包
│   ├── templates/                新建插件的模板，带一份给 AI 看的说明
│   └── fixtures/                 测试用的插件：一个把每个接口用一遍，一个专发坏消息
│
└── plugins/                      全部平放，不再分层
    ├── todos/  calendar/  timer/  clipboard/  music/  messages/  …
    └── agents/  agent-claude/  agent-codex/  agent-approval/  …
```

- **插件 77 个**，照[功能拆分表](features.md)数的。仍然平放：名字开头一样的自然排在一起，Cargo 官方也建议平放，[看过的 13 个多包仓库](../../research/platform/rust-repo-layouts.md)也都这么放。
- **主程序和命令行是两个程序。** 主程序是 `fuyu.exe`，双击打开的就是它，插件进程、助手进程也是它带参数起的。命令行代码在 `sdk/cli`，装在 `bin\fuyu.exe`；Mac 上是应用包里的 `Contents/MacOS/fuyu-cli`。旧版就是这么放的，这两个位置写在别人的 AI 工具配置里，不能变。AI 钩子调的 `fuyu relay` 另放一份在家目录的 `bin/`（默认 `~/.fuyu/bin/`），由主程序放、由主程序更新，路径不跟着安装位置变。
- **`libs/` 为什么在 `sdk` 里**：待办、日历、倒数日各有一份一样的农历表，十几个代理插件都要解析会话记录，插件之间又不许互相引用。放进 `sdk`，第三方也能用，官方就没有「内部专用」的东西。
- **`contracts/` 先分 12 个包**：island plugins agents ai capture media messages planner clipboard search info sync。拆分表里的契约逐个对过，都有地方放。哪个包改得勤，再拆细。

### 一个插件里面

```text
plugins/todos/
├── Cargo.toml        名字、版本、许可；清单也写在这里，全部的键见插件方案
├── README.md         市场的详情页；最后写数据放哪、两个系统差在哪
├── CHANGELOG.md      这个插件自己的更新说明
├── CHECKLIST.md      行为清单的条目，加旧代码的修复提交，做完一条勾一条，转正后删
├── assets/           图标、市场截图
├── text/             zh.toml  en.toml
├── src/
│   ├── lib.rs        入口，只登记：提供什么、放哪些页、订阅什么
│   ├── model/        数据和规则，纯函数，不碰系统
│   ├── store.rs      存取自己的数据；认得旧版的格式，好把旧数据接过来
│   ├── service.rs    实现契约
│   └── pages/        一个界面一个文件：island.rs trail.rs widget.rs settings.rs
└── tests/
    ├── *.rs          在普通电脑上直接跑，主程序是假的，不用开浮屿
    └── samples/      旧版写出来的真文件（去掉隐私），旁边放期望结果
```

- 清单全部的键，和一个写全的例子，在[插件方案「清单」](../plugins/v4-rust-plugins.md#清单)。
- 小插件只要 `Cargo.toml`、`README.md`、`text/`、`src/lib.rs`、`tests/`，别的用到再加。
- 官方插件和 `fuyu plugin new` 生成的一模一样，没有「官方专用」的文件。
- 替代品要过的契约测试放 `sdk/contracts/<领域>/`，第三方也能跑。
- 特别大的几个（AI 会话、剪贴板、手机远控）按 `src/` 的子文件夹分给两三个会话。

### 起名

- 文件夹名就是插件 id：`plugins/todos` 就是 `@fuyu/todos`。旧版 28 个官方插件的 id 照旧。
- 包名照路径来：`plugins/todos` 叫 `todos`，`app/system/net` 叫 `app-system-net`，`sdk/view` 叫 `fuyu-view`。`app-` 开头是为了和旧版的 `fuyu-kernel` 分开，免得编错。
- 开发包发出去叫 `fuyu-plugin`，代码里写 `fuyu::fs`、`fuyu::http`。
- 只给一个系统用的代码放 `win.rs`、`mac.rs`，或同名文件夹。CI 靠它决定要不要开 Mac 机器。

## 为什么是两个工作区

| | 合成一个 | 分两个（推荐） |
|---|---|---|
| 一个清单写坏 | 所有会话的 cargo 都报错。实测：`plugins/` 下多一个没有 `Cargo.toml` 的文件夹就会这样 | 只停那一半，另一半照常（实测） |
| 改了契约 | 一条命令就知道谁坏了 | 主程序那边要另编一次，交给脚本和 CI |
| 插件的 CI | 跑全部会编到 GPUI，要一个个排除 | 一台 Linux 就够 |
| 升级 GPUI | 可能连带换掉插件用的库，编出来的内容跟着变 | 互不影响 |
| 代码规矩 | 只能有一套，想放开一条就得整份重写（实测） | 插件禁 `unsafe`，主程序另一套 |
| CI 缓存 | 改任何一个插件的清单（标题、设置项都写在里面），主程序那份大缓存就要重存 | 各算各的 |
| 磁盘 | 一份 | 多一份。旧版一份约 15 GB；远程那台有 7 份检出，每份都要多出来，见[先后](#先后) |
| 先例 | Zed、Zellij 都这样，仓库里各有 4 个、13 个 wasm 插件 | 我们约 77 个，还有很多会话同时改 |

`sdk` 和 `plugins` 放同一个：改契约多半要连着改提供它的和用它的插件，一条命令就查完。选错了也好改，删掉 `app/Cargo.toml` 里的 `[workspace]`，把成员写到上一层就合并了。

**官方规则，和它对我们的意思：**

| Cargo 的规则 | 所以 |
|---|---|
| 一个工作区共用一份 `Cargo.lock`、一个 `target`；编译配置和补丁只认根上那份（[工作区](https://doc.rust-lang.org/cargo/reference/workspaces.html)） | 分两个，两边才能各定各的 |
| 成员可以写通配，建议平放（同上） | 写 `plugins/*`，加插件不用改名单。旧版 8 个成员写死在一行里，加一个就改那行 |
| 一次编几个包，它们依赖的特性会合到一起；不想合就分开编（[依赖解析](https://doc.rust-lang.org/cargo/reference/resolver.html)） | 和 GPUI 一起测，插件测的就不是发出去的样子 |
| 第 2 版解析器起，没在编的目标不合特性；第 3 版多了按 Rust 版本挑依赖；没有根包的工作区要手写版本（同上） | 两份都写 `resolver = "3"` |
| 加了 `--target`，产物放 `target/<目标>/`，过程宏按本机另编（[构建缓存](https://doc.rust-lang.org/cargo/reference/build-cache.html)） | 同一个 `target` 里，测试和 wasm 不打架 |
| 给某个包写死编译目标、把锁做细，都还没转正（[未稳定](https://doc.rust-lang.org/cargo/reference/unstable.html)） | 清单里写不了「插件只编 wasm」；同一个构建目录同时只能编一个，所以旧版一个、新版两个，各用各的 |
| 配置文件和工具链文件按**当前目录**往上找，不看 `--manifest-path`（[配置](https://doc.rust-lang.org/cargo/reference/config.html)、[rustup](https://rust-lang.github.io/rustup/overrides.html)） | 我们的脚本都在仓库根上跑，放进新目录的读不到。编插件一律走 `fuyu plugin build`，128 KB 的栈由它带上 |

## 谁能引用谁，谁来拦

`app` 里面也分上下，只许上面的引用下面的：

1. `fuyu` 入口，谁都能引用，别人都不引用它。
2. `shell`、`market`、`migrate`、`sandbox`、`system/all`：引用 `kernel`，用它的接口，向它登记。
3. `kernel`：只引用 `sdk`，不认识上面任何一个。所以换运行时、换实现，都不用动内核。
4. 画面另走一条：`shell` → `render` → `kit`。`render` 认识界面树，`kit` 只认识 GPUI。
5. `system/<组>`：只引用 `sdk/system` 和排在它下面的组（先后见[系统能力第 8 节](system-capabilities.md#8-分成几个-crate)），不碰 GPUI、外壳和内核。非要外壳帮忙的（到主线程去做、贴回前藏弹窗），由外壳启动时递一个入口进来。`shell/native`、`market`、`migrate` 可以直接用它。`system/relay` 是审批管道在主程序这一头，另可引用 `sdk/relay`。

| 规矩 | 谁拦 |
|---|---|
| `sdk` 不许引用插件和主程序 | 成了环 Cargo 直接报错（实测）；没成环的靠脚本 |
| 插件不许引用别的插件，也不许引用 `app` | Cargo 不拦（实测能引上），靠脚本 |
| GPUI 只许 `kit`、`render`、`shell/ui`、`shell/settings`、入口用。`shell/native` 不碰，所以选文件的系统窗口放 `shell/ui` | 脚本；再查一条：上层那份锁文件里不许出现 `gpui` |
| `app` 的源码里不许出现插件名 | 脚本。只放行「默认下哪些」和旧设置对照表 |
| 插件不许写 `unsafe` | 工作区统一的 lint |
| 新版不许引用旧目录，`include_str!` 也算 | 脚本。只放行 `docs/releases/` |
| `sdk` 用到的库，两份锁文件里版本要一样 | 脚本。不然同一份契约在两边编出来会不一样 |
| `Cargo.toml` 写坏的不许提交 | 提交里带了 `src/fuyu/` 下的 `Cargo.toml`，提交前的钩子就跑一次 `cargo metadata --offline --no-deps`，几秒钟；没装 Rust 的跳过。不然一个人写坏，插件那半边全停 |
| 命令行的包叫 `fuyu-command`，不叫 `fuyu-cli`：旧版已有同名包，照名字编容易编错 | 脚本查两边不重名 |
| `sdk` 每个包都是 MIT，离开这个仓库也能编 | 脚本看许可；CI 在一条命令里把要发的包都写上，跑 `cargo publish --dry-run`，它会解出来单独编一遍。一个一个跑，第一次上架前会失败，因为同伴还不在 crates.io 上。Zed 也这么分：主程序 GPL，给扩展作者的那个包 Apache-2.0，同一个仓库 |

**大小也要拦**，数字初定，白名单只减不增：

| 管什么 | 上限 | 为什么 |
|---|---|---|
| 一个插件的 `.wasm` | 小插件 600 KB，大的 1 MB | 插件的代码整份进内存，实测数见下。Zellij 的开发包连着主程序的公共包，521 行的插件编出来也有 1.7 MB |
| 一个包 | 平常不到 1 万行，过 2 万行要写理由 | 看过的 13 个项目里 8 个有大泥球，旧版的 `fuyu-kernel` 一个就占 63% |
| 一个文件 | 照旧：`.rs` 生产代码 800 行 | `scripts/check/check-file-size.mjs` 本来就会扫到新目录 |

`.wasm` 这一条由 `check-rust-crates.mjs --wasm <打包目录>` 查：量的是 `fuyu plugin build` 打出来的 `plugin.wasm`（裸 `cargo build` 带符号和 1 MB 的栈，体积和内存都偏大），一个也量不到就变红。每个插件默认按 600 KB；算大插件的登记进脚本里的 `BIG_PLUGINS`，每加一个在提交说明里写为什么，靠评审把关；1 MB 谁都不能过。

这条线是这样来的：

- 底子约 290 KB（`fuyu plugin new` 出来的空模板），每个插件都得背：协议类型、标准库、数字和文字格式化、`serde_json`、开发包，摊在一千多个小函数里，没有一块能整个砍掉。插件自己的代码平常不超过 300 KB。
- 体积的编译开关（`opt-level="z"`、`lto`、单个编译单元、去符号、`panic="abort"`、128 KB 的栈、链接时压缩重定位 `--compress-relocations`）`fuyu plugin build` 已经全开。本仓库在 `[workspace.metadata.fuyu]` 里启用 `optimize-wasm`。超过 600 KB 时，命令行用 Cargo 构建并调用独立的 `fuyu-wasm-opt`，对临时副本做体积优化，只取较小的结果。首次优化需要支持 C++20 的编译器，后续复用同一构建目录。不用全局安装 Binaryen，主程序、命令行和插件运行时都不链接它。
- `sdk` 里自己用的小映射一律用 `fuyu_api::SmallMap`，不用 `BTreeMap`：`BTreeMap` 每多一种键值就多编约 10 KB。
- 内存（`wasmi`，一个插件一个引擎，装起来、画一次页面）：空模板每个 1.09 MB，M1 的三个插件 1.22–1.65 MB；三种混着 40 个共多 55 MB。`.wasm` 每大 100 KB 约多占 0.15–0.27 MB。没算插件运行中自己攒的数据。整套的线是「默认那套全开，Windows 闲置内存不过 300 MB」。
- 开发包每次加东西跑一遍空模板，比上次大 10 KB 以上就在提交说明里写原因。

脚本只新写一个：`check-rust-crates.mjs`，放 `scripts/check/`，接进 `pnpm check` 和 CI，读 `Cargo.toml` 就行，不用装 Rust。现成的样子是 `tests/unit/settings/feature-boundaries.test.mjs`。

**从旧代码抄进 `sdk` 要当心。** 旧版 Rust 目录里有 156 个提交是别人写的，那些是 AGPL，不能直接变成 MIT。旧的 `packages/plugin-services`、`packages/plugin-view` 本来就是 MIT，可以抄。

## 很多会话一起写，怎么不撞车

1. **契约先行。** 先定好一个服务的方法和数据，再分头写提供它的和用它的。有假的主程序顶着，互相不用等。
2. **一个插件一个文件夹，一个会话。** 插件之间不许互相引用，只能走契约。
3. **主程序少几个人写。** `sdk`、内核、界面组件、每组系统能力各定一个负责的会话，别人要新能力就提需求。`sdk` 最要紧：它的 `Cargo.toml` 写坏，两个工作区一起停（实测）；改一个契约，用到它的插件都要重编。
4. **先照原样搬，再改设计。** 行为以[五份清单](features.md#行为清单)为准，想改的记下来，换代以后再改。
5. **同时写代码的先控制在 6–8 个会话。** 这是仓库现在的规定，编译也只排得下这么多：远程那台的预算是 18 个核，只编一个包的任务占 3 个，最多同时跑 6 个；编整个工作区的占 6 个，只能 3 个。所以提交前只编改到的那个包。
6. **每个插件做完交三样**：清单逐条打勾、自动测试、组件预览程序出的图。Windows 真机由一个专职会话，每批末尾集中过一遍；量帧数、CPU、内存时，那台机器上不编译。非得在 Mac 真机上看的，记进 [Mac 清单](mac-queue.md)，不等它。

**骨架由一个会话一次建齐**：所有文件夹、空包、两份锁文件，再加一个真插件 `system-indicators`。`plugins/` 空着时，上层工作区会直接报错（实测）。之后新建插件一律用 `fuyu plugin new`；它写好之前，头几个照 `system-indicators` 手建。

**行为清单怎么不漏：**

- 建插件文件夹时，把对应条目抄进 `CHECKLIST.md`，再把它旧代码的全部修复提交列进去，每条标一种：有测试、新版没这回事、已加条目。没标完不算做完。
- 旧版以后每个修复提交，要么同时改清单，要么在提交说明里写「清单不用改：原因」，不然提交时拦下。
- 主程序也要认领：`app/system/<组>/` 和 `app/shell/` 各放一份 `CHECKLIST.md`。剪贴板那一节最容易两头落空，这样分：监听归 `clipboard`，贴回归 `input`，弹窗归弹窗底座，Win+V 归 `hotkey`，其余归插件。

**集中写的文件要拆。** 旧版近一个月（11-23 起，约 4,200 个提交）改得最勤的 6 个文件，全是这种：

| 会撞的地方 | 旧版一个月改了几次 | 新版怎么办 |
|---|---|---|
| 集中登记的文档 | `docs/architecture/contracts.md` 218、`docs/architecture/src-tauri-map.md` 193、`docs/architecture/platforms.md` 146 | 不设总表，写在各自文件夹的 README 里。要总表时用脚本拼，不进仓库 |
| 生成后又提交的文件 | 设置搜索索引 144 | 设置项写在插件清单里，运行时现拼 |
| 文案 | 460 个提交碰过，光错误文案那个文件就 53 | 跟着插件走 |
| 公共依赖版本、锁文件 | 83、94 | 版本只写在工作区根上，一个会话管；插件要新的第三方库先提 |
| 装配代码 | 内核的 `lib.rs` 58 | 插件自己登记；`system/all` 一组一行 |
| 五份行为清单 | — | 很多会话都来打勾就会撞，所以拆进各处的 `CHECKLIST.md` |
| 契约 | — | 一个契约一个文件，专人管；改契约单独一个提交 |

## 要改的工具和检查

旧版的产品代码不动，但 `scripts/` 和 CI 里有 69 个文件写死了旧目录（全部列在[文末](#附写死旧目录的-69-个文件)），连同测试、钩子和规则，先要改的是下面 35 个。**不改就开写，会全绿，但根本没编译**（实测：只改新目录的 Rust，CI 只跑前端那一项，`test:changed` 只查行数）。

**建目录之前就要改好，不改会拖累旧版**（提前改没有坏处）：

| 文件 | 不改会怎样 |
|---|---|
| `.gitignore:14` | 只忽略旧版的 `target`，新版有两个（`src/fuyu/target`、`src/fuyu/app/target`）。`pnpm heavy` 会把它们当成改动，打包推到远程（`scripts/heavy/remote.mjs:115`） |
| `scripts/heavy/remote-job.ps1:116` | 远程机器切到没有新目录的旧提交时，第 202 行的 `git clean` 会删光新版的缓存 |
| `scripts/vite/watch-ignored.mjs:6` | 旧版的开发服务器会盯着新版的构建目录 |
| `eslint.config.js:68`、`tests/unit/settings/feature-boundaries.test.mjs:12` | 会走进新版的 `target` 里逐个找文件 |
| `.gitattributes` | 旧数据样本在 Windows 上可能被改换行，要标 `-text` |

**写第一行 Rust 之前，让工具认得新工作区：**

| 文件 | 现在 | 改成 |
|---|---|---|
| `scripts/check/rust-roots.mjs:4` | 只认一个 Rust 目录 | 一张表：每个工作区的 `Cargo.toml`、构建目录，下面几项都从它取。成员写了通配（`plugins/*`）的要展开成真实的文件夹，现在会把这串字原样交出来（实测） |
| `scripts/build/build-dirs.mjs:13`、`scripts/heavy/queue.mjs:157`（185、195）、`scripts/heavy/heavy.mjs:143`、`scripts/heavy/remote-target.ps1:2`、`scripts/heavy/remote-job.ps1:217` | 不管编谁，产物都进旧版的 `target/agents`，新旧两个 `fuyu.exe` 会互相覆盖、互相等锁 | 按 `--manifest-path` 选各自的 `target/agents` |
| `scripts/heavy/gate.mjs:110`、`scripts/heavy/resources.mjs:39`，还有上一行的 `queue.mjs`（161） | 不认 `fuyu plugin build` 和 `fuyu plugin dev`：直接跑不拦；经 `pnpm heavy` 跑，只当成 2 个核的轻活，派到没有编译缓存的那几份检出（实测） | 都当成 `cargo build` 来拦、排队、算核数。`dev` 一直开着，会一直占着名额，会话只用 `build`。`gate.mjs` 283 行的提示也补上新版的目录 |
| `scripts/build/prune-build-cache.mjs:10`（86、87、210） | 写死 8 个旧包名，只清一个目录 | 包名从清单读，三个目录都清 |
| `scripts/regression/test-changed.mjs:76`（258、290、291）、`scripts/mq/land-check.mjs:12`（202、203） | 只认旧目录 | 改到哪个包就测哪个；改了 `sdk`，连带测用到它的 |
| `rust-toolchain.toml:4` | 没写 wasm 目标 | 加 `targets = ["wasm32-wasip1"]`：标准库的取时间、随机数、打印在它上面会变成几个导入函数，插件进程接住就能用。小样用的是 `wasm32-wasip2`，最后用哪个由 [M0 第 8 样](../history/rust-rewrite-m0-spikes.md)定。旧版的 CI 缓存会重存一次 |
| `scripts/ci/scope.mjs`、`.github/workflows/ci.yml` | 没有新版的任务 | 见下一节 |
| `scripts/gate/rules.mjs:45` | — | 加两条：改 `src/fuyu/` 前先读 `src/fuyu/AGENTS.md`，改 `src/fuyu/app/` 前再读 `src/fuyu/app/AGENTS.md`。子目录的规则不会自动加载，没这两条就没人读 |
| `scripts/check/check-doc-paths.mjs:8`（10） | 不查 `src/fuyu/` 下的路径 | 加上。**只有它要和骨架放同一个提交**，不然文档里写的 `src/fuyu/` 路径会报不存在 |
| `scripts/check/app-dirs.mjs:2` | 没有新目录 | 加上，颜色、动效那几项就不扫它 |
| `scripts/mq/checkCommit.mjs`，提交前的钩子调的就是它 | 只查有没有写明文件 | 提交里带了 `src/fuyu/` 下的 `Cargo.toml`，就跑一次 `cargo metadata --offline --no-deps`；没装 cargo 就跳过 |
| `scripts/githooks/commit-msg` | 只拦 Claude 署名 | 改到旧版产品代码的修复提交，既没改行为清单、又没写「清单不用改：原因」，就拦 |
| `package.json:65` | `pnpm check` 里没有新检查 | 加上 `check-rust-crates.mjs` |
| `scripts/mq/bring.mjs:9`、`scripts/mq/peerReport.mjs:18`、`scripts/tasks/taskDirty.mjs:6`、`scripts/orchestrator/lease.mjs:9` | 只认旧的锁文件和热点文件 | 加上新的两份 |
| `scripts/release/bump.mjs:59` | 新版的提交会混进旧版的更新说明 | 取提交时排除 `src/fuyu` |
| `scripts/release/prebuild.mjs:19` | 新版一有提交，旧版预先编好的安装包就作废 | 把 `src/fuyu/` 算作不进旧安装包 |
| 根 `AGENTS.md`（17,848 字节，上限 24 KiB） | 有几句和新版相反，也没写旧版已冻结。12-23 还有新功能进旧版（`1493e86c2`） | 见[下面](#根规则改哪几行) |
| `docs/architecture/workflow/land.md`、`docs/architecture/workflow/rust-build.md`、`.claude/skills/fuyu-land/SKILL.md` | 改了 Rust 一律先跑 `pnpm mq:verify`；构建目录只列旧版的 | 写明那条只指旧版，加上新版的两个构建目录。推手看的是这三份，不会去读 `src/fuyu/AGENTS.md` |

`scripts/mq/autolandPlan.mjs:3` **不用加**：不加，新版的批次就只靠 CI 把关，不占本机那把一次 20–40 分钟的验证锁。`pnpm mq:verify` 的几步（检查、回归页、编旧版 exe）都是旧版的，新版的批次不跑它。

### 根规则改哪几行

| 根 `AGENTS.md` 的哪里 | 怎么改 |
|---|---|
| 开头的就近规则、「目录总览」 | 加 `src/fuyu/`，先读它自己的 `AGENTS.md`；写明旧版只修重大 bug，新功能一律不进 |
| 13 行「代码和脚本不写注释」 | 例外里加上：`sdk` 公开接口的 `///` |
| 30 行「Rust 构建与重任务」 | 构建目录加上 `src/fuyu/target/agents`、`src/fuyu/app/target/agents`；「改了 Mac 代码，提交前在 Mac 上跑一次 clippy」那条写明只指旧版，新版的 Mac 代码交给 GitHub 的 Mac 机器，见[先后](#先后)第 4 步 |
| 36 行「改了 Rust……先跑 `pnpm mq:verify`」 | 写明 Rust 只指 `src/desktop/tauri/` |
| 45 行，验证表的 Rust 那行 | 写明只指旧版；另加一行：改了 `src/fuyu/`，跑改到的包的测试和 clippy，其余交给 CI |

### 各项检查会不会扫到新目录

| 检查 | 会扫到吗 | 该怎么办 |
|---|---|---|
| 行数（`scripts/check/check-file-size.mjs:5`） | 会，`.rs` 上限 800 行，跳过 `target` | 该扫，不用改。插件 `tests/` 里的测试文件也算 800 行，超了就拆 |
| 无注释 | **没有这个检查**，只写在规则里 | `sdk` 的公开接口要写 `///`，得开个口子，见「定法」 |
| 颜色、动效、无障碍 | 不会，只看旧界面的 CSS 和 TSX | 不扫。新检查管一条：`kit` 以外不许写颜色值和毫秒数 |
| 多语言（`scripts/check/check-i18n.mjs:7`） | 不会 | 新检查：每个插件的中英两份键要一样 |
| 密钥字段（`scripts/check/check-secret-fields.mjs:5`） | 不会，写死了 5 个目录 | 不扫。它防的是密钥传给网页窗口，新版没有网页。日志和重放记录里不许有密钥，另写测试 |
| 文档链接 | 会 | 该扫 |
| 窗口命令、岛事件、外壳引用、`ctx.rust`、CSS 括号 | 不会，或者扫了也没东西 | 只跟旧版有关 |

## CI：加新版，不拖慢旧版

最近 30 次成功的 CI，一个 PR 从开跑到出结果中位 13.6 分钟，最慢 45 分钟。最慢的一项是 Mac：17 次里 12 次排队超过 5 分钟，最久 31.7 分钟。[免费账号](https://docs.github.com/en/actions/reference/limits)同时最多 20 个任务，Mac 只有 5 个。

| 新任务 | 机器 | 什么时候跑 | 跑什么 |
|---|---|---|---|
| `next` | Ubuntu | 改了 `src/fuyu/` 就跑。只动了 `app/` 时只查行数和依赖方向，不编译 | 行数、依赖方向、测试、clippy、改到的插件编成 wasm、`sdk` 要发的包一起试打包 |
| `next-app` | Windows | 改了 `app/` 或 `sdk/` | 主程序的测试和 clippy；改了 `sdk/cli/` 时，再编、再测 `fuyu-command` |
| `next-app-macos` | Mac | 改了 `mac.rs`、`mac/`、`sdk/cli/` 时跑编译、测试和 clippy；改了 `kit/`、`render/` 时跑截图比对；另外每晚全跑一次 | 主程序的编译、测试、clippy，插件进程也在这上面跑；界面截图比对；每晚那次再出一个能打开的 Mac 包，量一次内存 |

命令行要走本机管道、认父进程，这些代码在 Linux 上一行都编不到，所以 Windows 和 Mac 也要编它。

**新版的 Mac 那半只在 `next-app-macos` 里编和测**，用户的 Mac 不跑。这台机器是虚拟机，没有刘海、电池、蓝牙和第二块屏，要看这些的记进 [Mac 清单](mac-queue.md)。截图比对在 GPUI 的 Windows 版能后台出图以后，挪到 `next-app`。

三项都并进总闸 `check`，没过不让合。要改 `scripts/ci/scope.mjs`（186 起的分类、209 的总闸）和 `.github/workflows/ci.yml`（26 的输出、331 的 `check`）；每晚那次全跑是现成的。守住五条：

1. **只改旧版**：新任务全跳过，时间和现在一样。
2. **只改新版**：旧任务全跳过，包括前端那项。它现在写死了总要跑（`scripts/ci/scope.mjs:201`），中位 7.7 分钟。跳过它时，这一批只要带了 `.md` 或 `docs/`，就把 `docs` 任务打开：任务文件、断链、索引、路径这几项现在靠前端那项查，而 `docs` 只在整批都是文档时才开（200 行）。
3. **混在一批**：先堵一个坑。`scripts/ci/scope.mjs:138` 不看目录，一批里只要有一个旧版 Rust 文件，再带上新版任何一份 `Cargo.toml`，旧版的 Mac 任务就会被叫起来（实测）。
4. **缓存已经满了**：[上限 10 GB](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching)，现在 10.6 GB，其中 7.5 GB 是 6 个 PR 自己存的 10 份，别的 PR 用不上。新任务只在 `main` 上存（`save-if`），旧的两项也加这一句，就腾出来了。不加，新版一来就把旧版的挤掉。
5. **旧版的重大修复不等新版**：走现成的紧急通道 `pnpm mq:land --yes --only <提交> --urgent`。

## 发版

开发期新版用自己的应用标识，只出内部包，不碰旧版的发版脚本。换代时：

| 项 | 旧版谁做 | 新版要什么 |
|---|---|---|
| Windows 安装包 | `tauri build`，模板是 `src/desktop/tauri/windows/installer.nsi`（1,302 行） | 先 `cargo build`，再用 `tauri bundle` 只打包。模板拷过来照用，配置里把装 WebView2 设成跳过；`/P` `/R` `/UPDATE` `/ARGS` 四个开关不能变，旧更新器靠它们 |
| MSI、便携版、商店版 | 同一套脚本 | 都要留，见[五种装法](#五种装法怎么升怎么退) |
| Windows 代码签名 | 没有，安装包到今天都没签名 | 换代前把 SignPath 的申请办下来，只有你能申请 |
| exe 的图标、版本号、清单 | `tauri-build` | 自己写 `build.rs`；`scripts/release/comctl32-check.mjs` 那项检查跟过来（`scripts/mq/postmergeCheck.mjs:265` 也写死了旧目录） |
| Mac 的 `.app`、dmg、签名、公证 | `tauri build`，Developer ID 证书在 GitHub | 同样用 `tauri bundle`，证书和公证密钥不变。wasmi 不要额外授权 |
| 更新器 | `tauri-plugin-updater` | 自己写，放 `app/market`。清单、地址、签名格式一个字不改。**先下好配套的插件，再换主程序** |
| 官方插件 | 33 个内置功能编在程序里，28 个官方插件从市场装 | **安装包里一个都不带**，全从市场下。发版的先后：配套的插件先上架，再放主程序 |
| 离线插件包 | 没有单独的一份 | 全部官方插件的 `.fuyu` 打成一份，跟每次发版一起出，单独下载，从文件装 |
| 给更新包签名 | 本机跑 `tauri signer sign` | 照旧。它只是发版电脑上的工具，不进产品 |

[小样](../../investigations/performance/gpui-spike.md)验过：Tauri 的打包工具能直接打 GPUI 程序，旧更新器能升上来，Windows 3 秒、Mac 2 秒，也能退回去。**没验过的**：用的是另一个应用名、默认模板、临时签名；浮屿自己的模板、正式签名、公证都没走过。这一步别留到最后，[M0 第 11 样](../history/rust-rewrite-m0-spikes.md)就拿空岛走一遍，exe、MSI、便携版在 Windows 那台，dmg 在 GitHub 的 Mac 机器上。

打包工具不用 Node 也有：crates.io 上的 `tauri-cli`（12-13 是 2.13.1）。

### 五种装法，怎么升、怎么退

| 装法 | 怎么升 | 升级前谁备份 | 怎么退 |
|---|---|---|---|
| Windows exe | 旧版自己的更新器下载，装完重开 | 旧版，装之前自动存一份 | 新版里点「退回旧版」：先写好旧版认得的备份，再装旧版 |
| Windows MSI | 同上，更新器挑 MSI 的包。新的 MSI 安装时写个标记，新更新器照标记选包；认错了，会在旁边再装一份 exe 版 | 同上 | 同上，装回的也是 MSI |
| 便携版 | 浮屿只提示。用户自己下新的压缩包，盖上去 | 旧版不备份，所以新版第一次启动先把旧文件拷一份，再搬 | 点「退回旧版」写好备份，再给出旧压缩包的下载地址，用户自己换 |
| 商店版 | 商店自动更新 | 没有人。旧文件一个字不改，原样留着 | 浮屿里没有回退入口，只能再交一个更高的版本号等审核。所以最后才交：等 exe 版全放开满 30 天 |
| Mac dmg | 旧版自己的更新器直接换掉 `Fuyu.app` | 旧版，同 exe | 同 exe |

**五种装法换完主程序，插件都还没有**，要等新版第一次启动时下。原来开着的都装好，才算搬完；下不全，写明还差哪几个，能重试、能从文件装、能退回旧版，见[平台那份](features/platform.md#第一次启动升级没联网)。

旧版的备份不一定全，旧数据怎么搬、退回时写回哪几样、退回后又升上来听谁的，见[平台那份](features/platform.md#从旧版搬数据migrate)。

### 换代分三步放

1. **先进旧版的测试版通道**，满两周。
2. **正式版只在官网接口上放**，按 5%、25%、100%。GitHub 上先发成 Pre-release：旧更新器官网和 GitHub 都查、取版本高的那个，GitHub 上一设成 latest，就等于一次放给所有人。
3. **全放开以后**，再设成 GitHub 的 latest。30 天后交商店版。

哪一步出现丢数据、起不来，或者很多人的插件下不全，就停在那一步。官网接口在自己的仓库里，现在还不会按比例放，要先加；旧版一行不用动。

## 旧资源怎么用

| 资源 | 现在在哪 | 新版怎么用 |
|---|---|---|
| 更新说明 | `docs/releases/`，112 份 | **一份，新旧都读** |
| 图标源文件 | `docs/assets/logo/` | 一份，照它出图 |
| 图标成品、提示音、品牌图、字体 | `src/desktop/tauri/icons/`、`src/desktop/ui/assets/`，共约 3 MB | 拷一份：应用图标和字体进 `app/assets/`，品牌图和提示音跟着插件。git 按内容存，同样的文件不多占地方；不引用，旧目录才删得掉 |
| 文案 | `src/desktop/ui/i18n/`，132 个文件，每种语言 10,335 条 | 写个脚本导一次，按插件拆。8,915 条是纯文字；1,420 条带参数，其中 1,109 条直接换占位就行，311 条要人改 |
| 旧数据样本 | 现成文件只有几份（`packages/plugin-base/test/fixtures/`、`tests/fixtures/`），多数写在旧测试代码里 | 照行为清单「能直接搬的测试」抽成文件，放进各插件自己的 `samples/` |
| VS Code 扩展、手机协议和中转、像素水母 | `packages/` 里另外 4 个包 | 不动。扩展在打包时从这里取；手机协议照它的测试用 Rust 重写一份 |

## 旧路径哪些不能动

`packages/` 有 13 个包：9 个是旧插件平台，4 个是手机和 VS Code 扩展用的。顶层 `plugins/` 是旧市场，加旧版的 28 个官方插件。

| 路径 | 谁在读 |
|---|---|
| `plugins/index.json`、`plugins/revoked.json`、它们的 `.sig`、`plugins/packages/`、三份公钥 | 第 2 版市场时期的旧岛屿，地址写死在程序里 |
| `docs/assets/community/` | 旧版取群二维码 |
| `docs/plugins/`、`docs/features/` 里几份，根 `README.md` | 旧版界面和更新说明里的链接 |
| `plugins/v3/official/` | 已上架的按提交号取，搬走不影响；脚本和 CI 按目录找 |

**新版的插件和开发包不放这两处**，除了怕碰坏，还因为 CI 按目录认（实测）：放顶层 `plugins/`，每次都带起旧版的回归页和 Windows 任务，动了 `Cargo.toml` 再加上 Mac；放 `packages/`，每次带起回归页。

## 旧版退役以后

**`src/fuyu/` 一个文件都不用搬。** 收尾只有删和改引用：

- 删：`src/desktop/`、`plugins/v3/`、`packages/` 里旧插件平台那 9 个、`vendor/cordis/`、旧界面的回归页和单元测试、`scripts/plugins-v3/`。
- 留：上一节的在线路径（`plugins/v3/official/` 除外）、手机、官网、机器人。
- 要改引用的：官网从旧目录取品牌图和提示音（`src/website/vite.config.ts:14`、15）；发版产物和调度的数据库都放在旧版的 `target` 里（`scripts/orchestrator/cli.mjs:10`）。
- **宣传视频会断**：`src/video/` 有 16 个文件（含两份构建配置）直接引用旧界面，在浏览器里渲染成片。旧版一删就要换做法，可以用组件预览程序出图。

## 目录名叫什么

| 名字 | 好处 | 坏处 |
|---|---|---|
| **`src/fuyu/`**（推荐） | 旧版删掉以后还说得通：手机、官网、视频旁边，放着产品本身 | 和仓库同名，搜代码时要写全 `src/fuyu/` |
| `src/native/` | 一眼看出和网页版的区别 | 旧版没了就没有对照，看不出「原生」是相对谁说的 |
| `src/app/` | 短 | 和手机 App 分不清；里面还有插件和开发包 |
| `desktop/gpui/`（12-12 的方案） | 桌面端都在一起 | 旧版删了只剩它一个子目录，还得再搬 |

不用 `next`、`v2`、`rust` 这类词，它们过一年就不对了。CI 任务名可以叫 `next`，换代时改一下就行。

## 新目录的规则文件放什么

两份，各控制在 150 行以内。写插件的规则不另写，直接用随开发包发给第三方的那一份，这样官方看到的和第三方一样。

| 文件 | 放什么 |
|---|---|
| `src/fuyu/AGENTS.md`，人人先读 | 三个文件夹谁能引用谁；起名；测试和编译用什么命令（下面）；新建插件用 `fuyu plugin new`；改契约的顺序（先 `sdk`，再提供的，再用的；M5 之前可以改，谁改谁把用到的一起改掉，M5 起只加不改）；`sdk` 的公开接口写 `///`，别处不写注释；`CHECKLIST.md` 怎么填；公共依赖找谁改；从旧代码搬可以抄、不许引用；不碰旧目录；提交标题写 `feat(next/todos): …`，内部版期间不写 `Release note:` |
| `src/fuyu/app/AGENTS.md`，改主程序才读 | 加系统能力的三问；GPUI 只许哪几个包用；界面线程不读文件、不联网、不等插件；`unsafe` 只许在 `win.rs`、`mac.rs`；没有全局变量；谁开的归谁；不许出现插件名；改了 `mac.rs`、`mac/` 的，Windows 上编不到，要看 `next-app-macos` 的结果，红了自己修 |

```bash
pnpm heavy -- cargo test --manifest-path src/fuyu/Cargo.toml -p <包名>
pnpm heavy -- cargo test --manifest-path src/fuyu/app/Cargo.toml -p <包名>
pnpm heavy -- cargo run --manifest-path src/fuyu/Cargo.toml -p fuyu-command -- plugin build <插件的文件夹>
```

三条依次是：测插件和 `sdk`、测主程序、编插件。行数、中英双语这些沿用根 `AGENTS.md`，不重抄。

## 先后

1. **先建任务。** `docs/tasks/README.md` 的分组表加一行「H 纯 Rust 重写」，开一个总 issue。M0 的每样小样、工具改动、骨架各建一条子任务，都挂在它下面，不逐个开 issue。总 issue 的标题里不写编号，不然子任务挂不上去（`scripts/tasks/taskIds.mjs:147` 会核对）。
2. **改工具和 CI，单独一批。** 上面两张表里的都在这一批，只有 `scripts/check/check-doc-paths.mjs` 留给下一步。它碰了受保护的路径，要总管看过才能推。推完给旧版跑一次发版演练。
3. **一个会话建骨架**，两份规则文件和 `check-doc-paths.mjs` 一起进。主程序工作区的调试配置里给 wasmi 开最高优化，不然调试版里插件会很慢（照抄 Zellij）。开发版找插件的路径运行时再定，不写死在编译时。
4. **Mac 那半在 Windows 上写，在 GitHub 的 Mac 机器上编。** 用户的 Mac 不开发、不编译、不跑测试。
   - 改 `mac.rs`、`mac/` 的攒成一批再交，一批编一次。Mac 机器少，旧版的 Mac 任务也在排同一条队。
   - 推手想在合入前先看结果，用现成的 `pnpm mq:try --wait`，它把提交推到试跑分支跑一遍 CI。
   - 没有 Mac 真机盯着，更要把判断写进 `shell/core`：那里不分系统，在 Windows 上就能测。`mac.rs` 只剩调系统接口。
   - 要真机看的，写进 [Mac 清单](mac-queue.md)，不停下来等。
5. **量一次** GPUI 从零编多久、`target` 多大。Windows 那台 C 盘空着 890 GB，按旧版一份 15 GB 算，7 份检出放得下；要看的是编得慢不慢。太慢就装 sccache，它能跨工作区共用编好的依赖；或者少开几份检出。
6. **先把开发包里的组件和 `sdk/libs` 做好，再铺官方插件。** Zellij 反着来，自带插件各画各的，后来回头统一，[改了 142 个文件](../../research/platform/rust-repo-layouts.md)。
7. 分头写。

## 没核实的

- 没编译过。两个工作区只验到「Cargo 能解析、跨工作区能引用、坏一边不影响另一边、该报错的会报错」。
- GitHub 的 Windows 和 Mac 机器能不能编 GPUI、要多久；Mac 那台能不能后台出图。Linux 上跑插件测试也没试过。
- Windows 先换代、Mac 版晚发的那段时间怎么办，没查。`latest.json` 里只有一个版本号：Mac 上的旧版会看到一个没有 Mac 包的新版本；这时要给 Mac 旧版单独发修复，也没有地方放。
- 商店版装好是个空壳，插件全靠下载，商店审核让不让，没查。
- MSI 的标记和退回、便携版先拷再搬、官网按比例放，都还只写在纸上。
- `fuyu plugin build`、`fuyu plugin new` 都还没写，栈大小怎么带进去只在小样里用另一种写法做过；插件导出那两个函数的宏，会不会撞上「禁 `unsafe`」也没试。
- 小样当时用的哪条打包命令，报告里没写；`tauri bundle` 是照它的说明选的。
- 旧版一份 `target` 约 15 GB，是 12-09 在远程那台上记的；新版多大不知道。
- 插件数和契约分组照的是当天的拆分表，还会变。

## 附：写死旧目录的 69 个文件

在 `scripts/`、`.github/` 和根上的配置里搜 `desktop/tauri` 的各种写法，共 172 行，含 `eslint.config.js` 第 68 行。改脚本时，`tests/scripts/` 里对应的测试一起改。

**跟着新目录改的**，前面都列了，再补两处：`scripts/regression/test-changed.mjs:65` 的集成测试路径，`.github/workflows/ci.yml:172` 和 255 的旧缓存（只加 `save-if`）。

**只管旧版，不动：**

- `scripts/build/`：agent-prices.mjs 4，build-app-macos.mjs 31–32，dev-integrity.mjs 18，stop-running-island.mjs 61，verify-first-run-notifications.ps1 9、12
- `scripts/check/`：check-ctx-rust.mjs 17，check-island-events.mjs 5–6，check-release-notes.mjs 5–6，check-secret-fields.mjs 5，三份放行名单
- `scripts/plugins-v3/`：bench-china-mirrors.mjs 16，build-builtins.mjs 13，bundle-host.mjs 11，gen-rust-types.mjs 12、59–60，node-compat.mjs 11–12，release-resources.mjs 22
- `scripts/mq/`：autolandPlan.mjs 3–4，postmergeRuntimeChecks.mjs 27
- `scripts/macos/`：mediaremote-adapter.mjs 33，widgetkit-extension.mjs 15–18、268
- 其余：`scripts/gate/rules.mjs` 14–32，`scripts/regression/scan-tests.mjs` 10–62，`scripts/cordis/map.json` 9–10，`scripts/perf/sample-memory.ps1` 116，`scripts/mobile/fake-desktop/` 里的演示文字，`.github/workflows/node-compat.yml` 12、99、260

**换代或退役时改：**

- `scripts/release/`：dry-run-check.mjs 26、92，mac-build.mjs 72，mac-local.mjs 16，make-latest-json.mjs 7、11，post-publish.mjs 18，prepare-release-config.mjs 6–65，release.mjs 29–30，share-card.mjs 13、35，versions.mjs 5–7，windows-build.mjs 23–136
- `scripts/msix/`：manifest.mjs 25，package.mjs 71、133–135；`scripts/fuyu-cli/bundle.mjs` 38
- `scripts/mq/postmergeCheck.mjs` 265，`scripts/orchestrator/cli.mjs` 10–11
- `.github/workflows/`：release-macos.yml 49–165，release-windows.yml 48，release-windows-dry-run.yml 58、69；`.github/` 里三份说明文档
