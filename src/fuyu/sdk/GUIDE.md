# 写浮屿插件

浮屿支持 Rust 插件和 Node 插件。两种插件都用浮屿的界面节点，都不设插件权限。操作系统自己的授权照常生效。

- **Rust 插件**编成 `plugin.wasm`，在沙箱里运行。清单的 `runtime` 填 `"rust"`，省略时也按 Rust 读。
- **Node 插件**用 JavaScript 或 TypeScript 写，入口默认导出 `definePlugin(...)`，打包成 `plugin.mjs`。清单的 `runtime` 填 `"node"`。

本页主要讲 Rust 插件。下面的模板、编译目标和 wasm 体积限制只适用于 Rust。写 Node 插件请看 [Node 开发指南](node/GUIDE.md)。用 `FUYU plugin new counter --runtime node --author me --sdk <sdk>` 建项目，装好依赖后用 `plugin check` 检查，用 `plugin build` 打包。

设计里有、现在还用不了的东西，都收在最后一节「现在还没有的」。

## 1. 准备和命令

准备 Rust 1.88 以上和一份浮屿源码。打包前运行 `rustup target add wasm32-wasip1`。下面用本地源码，开发包按路径引用。

下面的 `<sdk>` 是源码里的 `src/fuyu/sdk`。已经建好的插件，看它 `Cargo.toml` 里 `fuyu-plugin = { path = ".../plugin" }`，去掉末尾的 `/plugin` 就是。

命令行 `fuyu` 从源码跑，记作 `FUYU`：

```bash
cargo run --manifest-path <sdk>/../Cargo.toml -p fuyu-command --
```

| 做什么 | 命令 |
|---|---|
| 新建插件 | `FUYU plugin new <文件夹> --sdk <sdk> [--author <名字>] [--template <模板>]` |
| 只检查，不编译 | `FUYU plugin check <文件夹> [--json]` |
| 查服务或接入点 | `FUYU plugin docs [名字]` |
| 测试（在插件文件夹里） | `cargo test` |
| 打包 | `FUYU plugin build <插件文件夹>` |
| 盯着文件，改了就重编 | `FUYU plugin dev <插件文件夹> [--app <主程序路径>]` |

- 在浮屿工作区的 `plugins/` 下新建时，省略 `--sdk` 会用工作区依赖。其他地方建议带上它，省略会写成 crates.io 版本号。
- 文件夹名就是插件名：小写字母开头，只含小写字母、数字、连字符。插件 id 是 `@<author>/<文件夹名>`，定了就别改。
- `plugin build` 打印包在哪、`plugin.wasm` 多少字节。**以打印出来的路径为准**：默认是 `<构建目录>/fuyu/<名字>/`，构建目录不一定是插件里的 `target/`（`--target-dir`、环境变量 `CARGO_TARGET_DIR`、cargo 配置都能改它，`pnpm heavy` 这类包装会设）。`--out <目录>` 直接指定包放哪。
- 命令要排队或改目录的环境（例如浮屿仓库自己要求 `pnpm heavy -- cargo …`），照那边的规矩包一层就行。

### 选一个起点

下面六个模板只生成 Rust 插件。每个模板都带中英文案、图标和一个测试。省略 `--template` 就用计数器。

要写 Node 插件，用 `FUYU plugin new <文件夹> --runtime node --sdk <sdk>`，别带 `--template`。检查和打包见 [Node 开发指南](node/GUIDE.md)。

| 模板 | 可以照着改的地方 |
|---|---|
| `basic` | 按界面语言打招呼 |
| `page` | 按按钮计数，重启后读回上次的数字 |
| `settings` | 在设置里切换敬语，页面跟着变 |
| `service` | 调用 `timer/v1` 读时区，用假定时器测试 |
| `command` | 登记一条加一命令，执行时打开页面 |
| `agent` | 把一家 AI 代理接进「AI 会话」，见[接一家 AI 代理](#接一家-ai-代理) |

### 先检查，再打包

`FUYU plugin check <文件夹>` 直接读文件，不调用 Cargo；写了 `native_page` 时会用 NSH 真编一遍页面。它看清单、图标、两份文案、服务名和接入点。服务按清单的 `uses` 和 `provides` 查，不分析 Rust 代码（打包时补的 `uses` 见第 9 节）。诊断给出文件、从 1 开始的行号和改法。缺文件或二进制文件用第 1 行。缺译文时指向另一份文案里已有的键。

加 `--json` 后，标准输出只有一个对象。`errors` 和 `warnings` 都是数组，每项有 `file`、`line`、`message` 和 `fix`。`wasm_bytes` 是已有包的字节数，没量到是 `null`。有错误退出码为 1，只有提醒或全部通过为 0。

源码目录下还没有包也能查。要量上一次的产物，用和 `build` 相同的 `--target-dir` 或者直接给 `--out <包目录>`。也能直接检查只有 `plugin.toml` 和产物的包目录，这时不查已编进程序的文案。检查不会判断包和源码是不是同一版。

### 在终端查用法

`FUYU plugin docs` 列出服务和接入点。试试 `FUYU plugin docs timer/v1`、`FUYU plugin docs commands`、`FUYU plugin docs island.page/v2`。带名字会显示签名、参数和例子。服务来自编 CLI 时的 `sdk/system` 和 `sdk/contracts`，接入点名来自 `sdk/api` 的 `Point::ALL`。列在契约里只说明 SDK 认识它，能不能用还要看主程序和提供服务的插件。

### 边改边看

先打开浮屿，退出安全模式。装好的 Fuyu Next（0.1.2 之后的版本）就行，在「设置 → 更多 → 开发者」里打开「开发者模式」；那一页有带好路径的命令可以复制，也能直接「加载文件夹」。自己编的调试版不用打开这个开关。用 `FUYU plugin dev <插件文件夹> --app <主程序路径>`，也可以把路径放进 `FUYU_APP`。Mac 可以给 `.app` 目录。没给路径时只编译打包。

第一次先打包，之后盯着 `src/`、`Cargo.toml`、`build.rs`、`plugin.toml`、`text/`、`assets/`、原生页面的文件夹和随包分发的说明文件。编译失败时看终端里的 Cargo 报错和源码位置。能认出插件时，浮屿也会显示错误，上一份包仍可用。已经从市场或文件装过同名插件时不会直接换掉，要在「开发者」页点「换成这一份」；调试版直接换。修好保存就重试。按 Ctrl+C 停止监听并清理临时错误文件，保留打好的包。

也可以用 `--out <某目录>/<名字>` 打包，再带环境变量 `FUYU_NEXT_PLUGINS=<某目录>` 启动开发版。这里填绝对路径。

## 2. 文件夹里有什么

| 文件 | 内容 |
|---|---|
| `Cargo.toml` | 依赖和清单 `[package.metadata.fuyu]` |
| `src/lib.rs` | 状态、界面、动作，末尾一行 `fuyu_plugin::export!(你的类型);` |
| `text/zh.toml`、`text/en.toml` | 中英文案 |
| `assets/icon.svg` | 图标 |
| `tests/*.rs` | 用假主程序的测试 |
| `README.md`、`CHANGELOG.md` | 会打进包里 |

默认模板里的类型叫 `Counter`，可以改名（`lib.rs` 末尾和 `tests/` 里一起改）。`[lib]` 的 `crate-type = ["cdylib", "rlib"]` 不能删。

## 3. 模型：状态 → 界面 → 动作

```rust
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Counter {
    pub count: u32,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Add,
}

impl Plugin for Counter {
    type Act = Act;

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        column([Node::from(metric(self.count)), button("加一").on(Act::Add).into()]).into()
    }

    fn act(&mut self, act: Act, _cx: &mut Cx<Act>) {
        match act {
            Act::Add => self.count += 1,
        }
    }
}
```

- **状态**是插件结构体的字段。每个动作之后开发包自动交给主程序存起来，重启、更新、崩溃后读回来，不用自己写盘。
- **`view`** 只读状态，返回整棵界面树。不用管哪里变了、什么时候重画。
- **`act`** 改状态。它不能等任何东西（没有 `async`、没有线程、没有 tokio 和 reqwest）。要等的事交给 `cx`，做完变成另一个 `Act` 回来。
- 用户点一下、任务做完、订阅来了东西，全都是一个 `Act`。

`Plugin` 的其他方法都有空实现，用到再写：

| 方法 | 什么时候调 |
|---|---|
| `start(&mut self, cx)` | 插件起来时。在这里订阅、登记定时、放收起条项目。要快，别在这里等别的插件 |
| `visible(&mut self, surface, visible, cx)` | 某一页开始显示、不再显示 |
| `settings_changed(&mut self, cx)` | 用户改了设置 |
| `command(&mut self, id, cx)` | 用户按了清单里的命令 |
| `fn rows(&self, request: RowsRequest<'_>) -> Vec<Row>` | 长列表要行。`request` 带 `surface`、`list`、`from`、`to` 和 `env`，见[自画设置块](#自画设置块) |
| `stop(&mut self, cx)` | 要停了 |
| `banner_delivery(&mut self, id, state, cx)` | 横幅显示了、还在排队，或无处显示 |
| `banner_closed(&mut self, id, why, cx)` | 一条横幅没了 |

`cx` 能做的事（读的那几样 `env` 也有）：

| 调用 | 作用 |
|---|---|
| `cx.t(键)`、`cx.tf(键, 值)` | 文案 |
| `cx.setting::<T>(键)` | 读设置 |
| `cx.time()`、`cx.utc_offset_minutes()` | 同一次采样的时间、当前时区比 UTC 快的分钟数 |
| `cx.locale()`、`cx.system()`、`cx.data_dir()` | 语言、`windows` 或 `macos`、自己的数据目录 |
| `cx.value::<T>()` | 这次操作带回来的值 |
| `cx.row()`、`cx.surface()` | 点的是哪一行、在哪一块上 |
| `cx.service::<契约>()` | 拿到一个系统服务 |
| `cx.run(任务, Act::某个)` | 跑一个任务，结果变成动作 |
| `cx.send(任务)` | 跑一个不要结果的任务（`Result<(), Failure>`），出错记日志 |
| `cx.watch(信号, 参数, Act::某个)` | 订阅，每来一次变成一个动作；返回值给 `cx.unwatch` 退订 |
| `cx.post(动作)` | 这个动作做完再做那个 |
| `cx.trail`、`cx.hide_trail` | 收起条项目 |
| `cx.banner`、`cx.hide_banner` | 横幅 |
| `cx.live_put(name, seq, value)` | 给实时通道送值，序号要递增。`value` 用 `fuyu_plugin::api::LiveValue` |
| `cx.edit(surface, 输入框的 key, Edit::Clear)` | 清空或改输入框里的字 |

`println!` 和 `eprintln!` 打的字进插件日志。

### `start` 里能做什么，什么时候停

- 在 `start` 里改状态会存下来，`cx.post` 也能用（排在 `start` 之后做）。这时没有用户操作，`cx.value()`、`cx.row()`、`cx.surface()` 都是 `None`。
- 浮屿启动时，开着的插件都会起来。没有页面可见、也没有事在做时，闲 10 分钟会被收起来（状态先存好）；用户打开页面、点它的收起条或横幅、订阅来了东西，再起来，重新走 `start`。
- 主程序给每条消息的计算量有上限，超了当成死循环，插件会被重启，十分钟内三次就停用。数据会越攒越多的地方（读一整张表、搬旧数据、给搜索列清单）要分几轮做：`fuyu_system_base::timer::Pace` 在 `cx.run` 的任务里数处理了多少字节，够一轮就歇一下；查数据库用 `each` 代替 `collect`，来一段处理一段；写库每次只写一批，写成了再写下一批。
- 存盘失败不要马上重试。用 `retry_after(连着失败几次)` 定下次的时间，5 秒起，每次加倍，最长 5 分钟，同时在页面上说一声。
- 插件的内存只涨不还。搬完一大批数据、都存好以后，用 `cx.start_afresh(true)` 请主程序重开自己一次，好还掉撑大的那部分；又有没存好的，用 `false` 收回。主程序会等没有页面可见、手上也没事时才做，每次打开只照做一次。
- 收起来之后订阅和定时照样能叫醒它，前提是 `start` 里登记了订阅。

### 存不下来和读不回来

- 结构体上写 `#[serde(default)]`。以后加字段才读得回旧状态；读不回时插件启动失败。改一个字段的类型同样读不回，要改就换个字段名。
- 能重新取到的东西（缓存、订阅号、正在加载的标记）标 `#[serde(skip)]`。注意插件闲 10 分钟会被收起来，下次起来这些字段是空的。
- 不能写进磁盘、收起来以后又想留着的东西（用户选中的原文、没发出去的问题），字段照样标 `#[serde(skip)]`，再实现 `in_memory` 交给主程序拿着，`bring_back` 在 `start` 之前还回来：

  ```rust
  fn in_memory(&self) -> Option<serde_json::Value> {
      (!self.words.is_empty()).then(|| json!(self.words))
  }

  fn bring_back(&mut self, kept: serde_json::Value) {
      self.words = kept.as_str().unwrap_or_default().to_owned();
  }
  ```

  它只在主程序的内存里，不进状态文件、日志、流水和录像。插件闲置停掉、出错重开、更新后都还在；浮屿退出、插件停用、移除或换了来源就没了。最多 1 MB，和发布的状态一起算在 16 MB 里，超了留着上一份。还在一段段到的东西等到齐了再交，每次变了都会整份重发。测试用 `Fake::memory` 和 `Fake::in_memory`。
- 测试中用 `Fake::new().strict()` 模拟状态和内存上限。此时 `emit` 只送给空参数的订阅。带参数用 `emit_for`。用 `take_refreshes()` 区分整页和列表刷新。
- 状态最多 1 MiB，超了主程序不存。大数据放数据文件或 `db/v1`。
- 状态没存进磁盘（盘满、文件被占用、太大）时，主程序叫一次 `state_saved(false)`，存进去了再叫一次 `state_saved(true)`；写盘失败它自己会重试。存着用户亲手写的东西的插件要在页面上说「没存上」。这个标记标 `#[serde(skip)]`。测试用 `Fake::state_saved`。

### 一条消息装多少

- 插件和主程序之间一条消息最多 4 MB（`fuyu_api::MESSAGE_LIMIT`），调用、答复、信号、画面、状态都算；一个动作里一共最多发 15 MB。字节走 Base64，所以 `Bytes` 一次最多带约 3 MB。
- 超了不会让插件崩：那条不发，调用当场得到 `Failure::TOO_LARGE`，插件日志写明是哪个调用、多大。主程序答过来的太大时，拿到的也是这个错误。要给用户看的话，自己说一句「太大」。
- 读借来的字节用 `fuyu_system_base::blob::each_piece`，一次 512 KB（一轮能做的计算有限，一次读 4 MB 再逐字节看会超）；`blob/v1` 的 `read` 一次最多 3 MB。写长的东西分几条：文件用 `write` 开头、`append` 接着写，数据库分几行存、最后在一个事务里拼好。能按编号或路径交出去的（`Data::Blob`、`Data::Path`）就别把内容搬进插件。
- 假主程序守同样的上限，测试里拿真实大小试一次：4K 屏的截图常有 3 到 10 MB。

### 动作里带数据

```rust
#[derive(Serialize, Deserialize)]
pub enum Act {
    Remove(String),
    #[serde(skip)]
    Got(Result<Answer, Failure>),
}
```

- 按钮等控件上挂的动作要写得成 JSON，**不能**标 `#[serde(skip)]`。标了的话编得过，点下去却什么都不发生，日志里只多一行 `unknown action`。
- 只由任务和订阅产生的动作可以标 `#[serde(skip)]`，里面就能放不能序列化的类型。
- `Act` 里的东西要能跨线程，别放 `Rc`。

## 4. 界面节点

Rust 插件从 `fuyu_plugin::view` 引入节点。Node 插件用 `@fuyu-app/plugin` 导出的 `view` 创建节点，支持哪些节点看开发包导出的 `nodes`。

颜色和字号只写语气 `Tone`（`Plain` `Dim` `Accent` `Good` `Warn` `Danger` `Info`）和档位 `Size`（`None` `Xs` `S` `M` `L` `Xl`）。要用自己的颜色，看[自己的颜色](#自己的颜色)。

**`column` 和 `row` 里放不同种类的节点时**，第一个写 `Node::from(…)`，后面的写 `.into()`，否则编不过。同一种的直接放。

### 画界面的四种办法

插件界面按**谁来画**分四种，拿不准就用组件：

| 办法 | 给什么 | 谁来画 | 能放哪 | 开着多占内存 | 怎么写 |
|---|---|---|---|---|---|
| 填内容 | 文字、图标、按钮、设置项 | 浮屿 | 收起条、浮条、悬停卡、横幅、侧边翼、菜单、设置页 | 几乎没有 | `cx.trail` / `cx.banner` / `cx.hover` / `cx.put_line` / `cx.wing_action`、清单 `commands` / `settings`（见第 5、7 节） |
| 组件 | 一棵组件树（含自定义配色、动效和画布） | 浮屿 | 岛页、页头按钮、收起条正中、首页和桌面组件、托盘卡、引导步骤、所有窗口、自画设置块 | 几乎没有 | `Plugin::view` + `fuyu_plugin::view::*`（本节） |
| 原生页面（试用） | TSX 页面（`nsh` / `nsh/base`） | 单独小程序，系统控件 | 只有普通窗口 | Mac 约 27 MB，Windows 约 69 MB | 清单 `native_page`（见[用原生页面画窗口](#用原生页面画窗口)） |
| 网页窗口 | HTML、CSS、JS | 系统网页控件 | 只有普通窗口 | Mac 约 52 MB，Windows 约 165 MB | 清单 `page`（见[用自己的网页画窗口](#用自己的网页画窗口)） |

- 原生页面目前在试用：仅官方插件和开发者模式（`FUYU plugin dev`）可用，且仅支持 Windows x64 和 Apple 芯片 Mac，其余情况退回画 `view`。
- 网页和原生页面都支持加 `page_by_choice = true` 与 `view` 并存，由用户在插件设置里切换。

### 排版

```rust
column([Node::from(text("标题")), row([button("甲"), button("乙")]).into()])
    .gap(Size::M)
```

`row` 是横排，`column` 是竖排。可以接 `.gap(Size)`、`.padded()`、`.card()`、`.align(Align::Between)`、`.grow()`、`.wrap()`、`.title("最近")`、`.foldable("key", false)`（可折叠，要同时有标题）、`.on(动作, "读屏名字")`（整块能点）、`.push(节点)`。

### 文字、时间、图标、角标

```rust
text("三条未读").dim().size(Size::S).lines(2)
text(env.tf("page.total", &[("n", &3)])).bold().grow()
time_text(Clock::Countdown(env.now_ms() + 60_000)).size(Size::L)
time_text(Clock::Ago(updated_ms)).tone(Tone::Dim)
icon("timer").tone(Tone::Accent)
badge("新").tone(Tone::Warn)
Badge::of(BadgeKind::Count(12))
```

- `Clock` 有 `Countdown(到点时刻)`、`Elapsed(开始时刻)`、`Ago(时刻)`、`At { at, zone }`、`Now { zone }`、`Held(时长)`。都是毫秒。主程序自己走字，插件不用每秒醒。
- 几点几分（`At`、`Now`，时间线左边的时间也是）按系统的 12 / 24 小时制和时区画，系统里改了约 10 秒内跟着变，插件不用管。自己用 `format!` 拼的时间不会跟着变，而且插件读不到系统的时制，所以要显示时刻就用 `time_text`。
- 带链接、加粗混排用 `Text::rich([Span::new("看"), Span::new("这里").link("https://…")])`。
- 图标名是 [Lucide](https://lucide.dev/icons/) 的名字。写错了不报错，只是画不出来。要放自己的图或 `IconSource` 的其他来源，用 `Icon::of(IconSource::Asset("blob:7".into()))`，按钮、菜单项、提示条、选项上接 `.icon_of(…)`：`IconSource::Asset` 里没有前缀、以 `.svg` 结尾的是包里的 SVG，跟着文字颜色走；其余的（包里的 png/jpg/webp/gif/bmp、`"data:…"`、`"blob:7"`）当图片画，用它自己的颜色，动图只画第一帧。

### 自己的颜色

```rust
text("工作").color(Color::new(0xe04f9b))
badge("录制中").color(Color::pair(0xb3261e, 0xff6b6b))
series("心率", self.beats.iter().copied()).color(Color::new(0xff5a5f))
```

- `Color::new(0xRRGGBB)` 深浅两种外观共用，`Color::pair(浅色用的, 深色用的)` 各写一个。Node 写 `view.color('#b3261e', '#ff6b6b')`，填在 `color` 里。
- 能填的有 `text` 和里面的 `Span`、`time_text`、`icon`、`badge`、`metric`、`progress`、图表的每组数据。填了就不看 `tone`。`progress` 写了 `steps`，到了那一档仍用那一档的语气。
- 颜色和底色太近时，浮屿保住色相、调深浅，保证看得清。画布里的颜色照原样画，自己看深浅。
- 能表达「好、坏、提醒」的仍写语气，用户换主题时跟着变。
- 老主程序不认识颜色，按 `tone` 画，不用另写退路。真要分两种画法就查 `env.supports_feature("color")`，Node 用 `env.supports('color')`。

### 整块的底和整页配色

```rust
column([…]).backdrop(Backdrop::new(Color::new(0x1e1b4b)).fading(Color::new(0x7c3aed)).border(Color::new(0xa78bfa)))
column([…]).colors(Colors::new().base(Color::pair(0xfff7ed, 0x2b1a10)).accent(Color::new(0xc2410c)))
```

- `.backdrop(…)` 给一块铺纯色或双色渐变，可以加边框和圆角。里面的字、按钮、输入框按这个底重新配，不用自己算深浅。渐变按 `color` 那一头配，另一头别差太远。
- `.colors(…)` 换强调色、底色、文字色，写在最外面那层就是整页换。只填要换的。
- 横幅、托盘卡、页头和收起条正中和别的插件挨着，那里只认强调色。
- 有自己的配色就在清单里写 `own_look = true`。设置里会给用户一个「用插件自己的配色」开关。用户关掉、或者开着高对比度时，`color`、`backdrop`、`colors` 都不生效，按 `tone` 和 `card` 画，所以语气和 `.card()` 照样写上。

### 进场、离场和呼吸

```rust
column(cards).motion(Motion::enter(Pose::hidden().shifted(0.0, 12.0)).stagger(40))
column([…]).key("tip").motion(Motion::enter(Pose::hidden()).leave(Pose::hidden().shifted(24.0, 0.0)))
row([…]).motion(Motion::new().pulse(0.4, 1600))
```

- 只有 `column` 和 `row` 能写。插件说从哪到哪，每一帧由浮屿画，插件不会被叫醒。能改的是透明度和位置，不能整块缩放、旋转。
- `.stagger(40)` 让里面的东西一个接一个进场，外面这层自己不动。
- `.leave(…)` 要写 `key`。那一块从界面里拿掉以后，浮屿把它原样多留一会儿，点不了；里面的列表和输入框这时是空的。播完它占的地方才收起来。
- `.millis(…)` 最长 600，延迟加错开最长 400，超了按上限算。曲线有 `Out`（默认）、`InOut`、`Linear` 和 `Curve::Bezier((x1, y1, x2, y2))`。
- 同一块留着不动就不会重播。想重播换一个 `key`。
- 一个画面最多 40 块同时动，多的直接到位。列表的行里不动。首页组件、桌面卡片、横幅和托盘卡里 `pulse` 不动。
- 用户开了减少动态效果就直接到终点，别把要紧的信息只放在动画里。

### 整块没内容

```rust
empty("还没有记录").hint("点下面加一条").action(button("加一条").on(Act::Add))
empty("没有播放").icon("music")
empty("正在加载").kind(EmptyKind::Loading)
empty("没取到").kind(EmptyKind::Failed)
```

### 图片

```rust
image("assets/cover.png", "封面")
image("assets/cover.png", "封面").width(80).ratio(1.0).radius(Radius::Pill).on(Act::Open)
image("assets/shot.jpg", "截图").contain().tallest(200)
```

- 第一个参数填**插件包里**的路径、`"data:thumbs/a.png"`（自己数据目录里的文件）或 `"blob:7"`（`blob/v1` 里自己手上的 7 号，按内容认格式），和 `IconSource::Asset` 一样；只认 png、jpg、webp、gif（在图片框里会动，在图标位只画第一帧）、svg、bmp，一张最多 25 MB。别的本机路径放不了。
- 第二个参数是读屏名字，必须填。
- 不填 `.width` 就撑满给它的地方。**放在列表行里（`.lead`、`.trail`）要填宽**，不然没有地方可画。
- 不填 `.ratio` 照图片本身的。默认铺满、多出来的裁掉；`.contain()` 整张放全。
- `Radius` 有 `Small`、`Medium`（默认）、`Large`、`Pill`。
- 要打进包里的图片放 `assets/`。

### 网址图片和二维码

- `image("https://example.org/cover.png", "封面").width(120)`。Node 插件用 `view.image({ asset, name })`。浮屿在后台下载，同一网址复用内存缓存。只接收公网域名的 HTTPS 默认端口，不跟随跳转。PNG、JPEG、WebP 的类型要和文件内容一致。最多 4 MiB、每边 4096 像素，显示时取最长边不超过 1024 的静图。
- `qr("https://example.org", "主页二维码").width(160)`。Node 插件用 `view.qr(text, name, { width: 160 })`。原文按 UTF-8 算 1 到 2048 字节，只在本机生成。二维码始终完整显示，内容长时加大宽度。
- 两种都要写读屏名字。加 `.on(…)` 就能用 Tab 选中、回车点击。

### 雪碧图

```rust
sprite("呼吸灯", "assets/light.png", (64, 64), "idle", [
    SpriteFrame { column: 0, row: 0, millis: 120 },
    SpriteFrame { column: 1, row: 0, millis: 180 },
]).height(32)
```

- `atlas` 用包内图片、数据目录或 blob。`cell` 是原图里一格的宽高，列、行从 0 起。只在换动作时改 `action` 和 `frames`，主程序循环播放。Node 插件用 `view.sprite({ name, atlas, cell: [64, 64], action, frames, height: 32 })`。
- 每格宽高和显示高度最多 2048，显示宽度最多 4096。每个动作 1 到 256 帧，每帧至少 20 毫秒。格子必须在图内，右边和下边不超过原图坐标 8192。
- 看不见时暂停，减少动态时只画第一帧。播放时可点一下或用 Tab 和回车暂停、继续。读屏只报名字和播放状态。

### 看图框

看图框能缩放、拖动和旋转。它只接收包内路径、数据目录或 blob。

```rust
viewer("assets/map.png", "地图").height(360).on_turn(Act::Turned)
viewer("assets/shot.png", "截图").words([Overlay { text: "确定".into(), x: 40.0, y: 30.0, width: 120.0, height: 36.0, ..Overlay::default() }])
```

- `.height(…)` 是框高，默认 240；宽撑满。名字必填。
- `.words(…)` 在图上盖字（译文一类），位置按图片自己的像素算；`.words_opacity(…)`、`.opacity(…)` 是 0 到 1；`back`、`front` 写 `#rrggbb`。
- `.bare()` 不画底下那排按钮。
- 用户转了方向发 `.on_turn(…)`，`cx.value::<u8>()` 是顺时针转了几个直角。缩放和拖动主程序自己记，不通知。

### 代码、改动、Markdown

```rust
code(source).language("rust").lines(20)
diff(before, after).name("src/lib.rs").language("rust").lines(40)
diff_rows([DiffRow::Skipped(12), DiffRow::Removed { old: 13, text: "a".into() }, DiffRow::Added { new: 13, text: "b".into() }])
markdown(answer).writing(self.streaming).lines(8)
```

- `code`：带复制按钮。超过 `.lines` 折起来，`0` 不折；默认长行折行，`.nowrap()` 改成横着滚。
- `diff`：给前后全文主程序自己比；已经有现成的行就用 `diff_rows`，行号从 1 起。
- `markdown`：还在往后写时开 `.writing(true)`，写了一半的记号也画得像样。链接只有 `http`、`https`、`mailto` 能点，点了主程序打开，插件不用管。不认 HTML。Markdown 里的图片不会自动联网。要显示网址图片，另放 `image` 节点。
- 一棵树写成 JSON 最多 256 KB，长内容要自己截。

### 对话

```rust
chat("ask", "问答", [
    ChatTurn::new("q", "我", [ChatBlock::Text("怎么写？".into())]).mine(),
    ChatTurn::new("a", "助手", [ChatBlock::Text("可以".into())]),
]).writing(0)
```

- 用稳定的对话和轮次 id。正文 `Text` 和思考 `Thinking` 按 Markdown 排版。另有 `Code(code(…))`、`Diff(diff(…))`、`Tool { name, output }` 和 `Error`。连续工具默认折成一组，单个结果最多 8192 字节。一次最多 200 轮、共 500 块。不能放在列表行、表格单元格或预览里。
- 流式回答用 `.writing(已收到的序号)` 标出最后一块，限正文、思考或代码。每次重画可交完整记录。已经交过开头、能保证每段都送到时，也可以只交 `chat("ask", "问答", []).append(ChatAppend { turn: "a".into(), seq: 1, text: "这样写".into(), done: false })`。
- 每段最多 8192 字节，追加后末块最多 64 KiB。序号每次加一，最后一段设 `done: true`。重复片段跳过，缺段时提示等待同步。重开、跳号、可能合并多次刷新时交完整记录。Node 插件用 `view.chat({ id, name, turns, writing: true })` 或 `view.chat({ id, name, append })`。
- 上翻后新字不会把人拉走。End 或「回到底部」恢复跟随。Tab 能到复制和工具按钮，回车操作。

### 按钮

```rust
button("保存").primary().on(Act::Save)
button("删掉").danger().confirm("确定删掉？").on(Act::Remove(id))
button("刷新").icon("refresh-cw").busy(self.loading).disabled(false).on(Act::Refresh)
Button::icon_only("x", "删除").on(Act::Remove(id))
```

只有图标的按钮必须给名字（第二个参数），它是读屏名字和悬停提示。

带 `.confirm("确定删掉？")` 的按钮要点两次：第一次只把按钮上的字换成这句话，什么都不发生；4 秒内再点一次才执行。不再点就是取消：过了 4 秒、按 Esc（焦点在它上面时）、页面收起、按钮不见了，都会变回原样。点别的按钮**不会**取消它。不用自己做“确定吗”的状态。

替用户答应一件事的按钮（例如放行 AI 的一条命令）要带印记，印记由管这件事的能力给：

```rust
let allow = Respond { id, digest, reply: Reply::Allow };
button("允许").seals(allow.seal()).on(Act::Allow)
```

用户按了它，插件紧接着送出的那一份 `respond` 才算数：内容和印记对不上、同一下用第二次、经别的插件转手、过了 10 秒，都被拒（`not-user`）。答复随输入框变的，画的时候按当时的字算印记。拒绝和交回不用带。带印记的按钮出现半秒后才能点。

要用户看完内容再决定的按钮（例如审批）加 `.after_reading()`：内容超过一屏时滚到底才能点，它的快捷键在那之前只翻页。现在只有横幅上的按钮认它，页上的按钮照常能点。

### 输入和选择

控件带回来的值在 `act` 里用 `cx.value()` 读：

| 节点 | 带回来的值 |
|---|---|
| `toggle` | `bool` |
| `choice` | `Vec<String>`（选中项的 id） |
| `select` | `String` |
| `slider` | `f64`（数字一律按 `f64` 读） |
| `input` | `String` |
| `tabs` | `String`（点中的标签 id） |

```rust
toggle("显示秒", self.seconds).hint("在时间后面").on(Act::Seconds)
choice("单位", [Opt::new("c", "摄氏"), Opt::new("f", "华氏")]).pick("c").on(Act::Unit)
select("城市", [Opt::new("bj", "北京"), Opt::new("sh", "上海")]).value("sh").on(Act::City)
slider("音量", 0.0, 100.0, 40.0).step(5.0).on(Act::Level)
input("name", "名字").placeholder("回车确定").submit(Act::Named)
input("filter", "筛选").value(self.filter.as_str()).on(Act::Filter)
tabs(self.tab.clone(), [
    Tab { id: "open".into(), label: "进行中".into(), ..Tab::default() },
    Tab { id: "done".into(), label: "做完的".into(), ..Tab::default() },
])
.on(Act::Tab)
```

- 放着的歌、倒计时这类自己走的滑条：`slider("进度", 0.0, 总毫秒, 当时的毫秒).step(1000.0).runs(当时的 Unix 毫秒, 1.0).clock().wheel(5000.0)`。主程序自己往前走，不用每秒重画；拖着时停在手上，松手交一次。`.clock()` 在旁边写 `分:秒`，`.wheel(…)` 是滚轮一格改多少，负数反着来。停下来就去掉 `.runs`。
- `select` 会占满整行。和输入框并排时各包一层 `column([…]).grow()`，不包的话输入框会被挤得看不见。
- `input` 的两个参数是 `key`（同一棵树里唯一）和读屏名字。`.submit()` 按回车交；`.on()` 停手 300 毫秒交一次，`.send(SendWhen::Every)` 每个字都交，`.send(SendWhen::Enter)` 只在回车时交。
- 每个字都交的框（搜索框）里有字时，按 Esc 先清空，空着再按才关小窗或收起岛。想按一次就离开，写 `.escape_leaves()`。
- `.on()` 和 `.submit()` 可以一起用：打字时走 `on`；按回车只走 `submit`（`cx.value()` 是框里全部的字），不会再为同一段字走一次 `on`。
- 打完字不等 300 毫秒就点按钮，字不会丢：框先把字交给 `on`，按钮的动作后到。例外是时间、数字框里还没写规整的内容（`1830`、`9.50`），这时按钮可能先到。
- `.kind(InputKind::…)` 只有 `Text`、`Password`、`Number`、`Time`。**没有日期选择器**，日期用文字框自己解析。
- 数字、时间框填错时主程序自己显示一行红字，也不交给插件。插件**没法把输入框标红**或挂错误提示，自己校验出的问题在框下面放 `text(…).tone(Tone::Danger)`。
- 框里的字归主程序，`.value()` 只是初值。要清空用 `cx.edit(&surface, "name", Edit::Clear)`（`Edit` 在 `fuyu_plugin::api` 里）：

```rust
Act::Named => {
    self.name = cx.value().unwrap_or_default();
    if let Some(surface) = cx.surface().cloned() {
        cx.edit(&surface, "name", Edit::Clear);
    }
}
```

- 同一种动作要带上是哪一项时，放进动作里：`toggle(…).on(Act::Done(id))`，值照样用 `cx.value()` 读。

两个框一个按钮：框各自用 `.on()` 把字记进状态，按钮读状态。

```rust
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Days {
    pub name: String,
    pub date: String,
    pub problem: String,
    pub days: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Name,
    Date,
    Add,
}

impl Plugin for Days {
    type Act = Act;

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        let mut page = column([
            Node::from(input("name", "名字").on(Act::Name)),
            input("date", "日期").placeholder("2027-01-01").on(Act::Date).into(),
            button("添加").primary().on(Act::Add).into(),
        ]);
        if !self.problem.is_empty() {
            page = page.push(text(self.problem.as_str()).tone(Tone::Danger));
        }
        page.into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Name => self.name = cx.value().unwrap_or_default(),
            Act::Date => self.date = cx.value().unwrap_or_default(),
            Act::Add if self.name.is_empty() || self.date.len() != 10 => self.problem = "名字和日期都要填".into(),
            Act::Add => {
                self.problem.clear();
                self.days.push((std::mem::take(&mut self.name), std::mem::take(&mut self.date)));
                if let Some(surface) = cx.surface().cloned() {
                    cx.edit(&surface, "name", Edit::Clear);
                    cx.edit(&surface, "date", Edit::Clear);
                }
            }
        }
    }
}
```

`cx.edit` 改框里的字不会触发 `on`，状态要自己一起清。

多行的用 `textarea`：

```rust
textarea("note", "备注").value(self.note.as_str()).on(Act::Note)
textarea("say", "回复").send(SendWhen::Enter).lines(1, 6).history().submit(Act::Send)
```

- 第一个参数和 `input` 的 key 是同一套，不能重。`.value()` 同样只是初值，要改用 `cx.edit`。
- `.on(…)` 按 `.send(…)` 交字，和单行框一样，打完立刻点按钮也是字先到。
- `.submit(…)`：`SendWhen::Enter` 时按回车交（Shift+回车换行），其余时候按 Ctrl+回车交。
- 又要实时的字又要回车提交（翻译框）：`.send(SendWhen::Every).enter_submits().on(…).submit(…)`。用默认的停手时机时，刚打完就回车只来 `submit`，字以它带来的为准，不会再补一次 `on`。
- 收贴进来、拖进来的图片：`.pictures(还能收几张).on_pictures(Act::Kept)`。存成 blob 才交，`cx.value::<Vec<u64>>()` 是这次新存的编号，按贴的顺序；框里还没交的字先到。交了就归你，框里不留：自己画（`image("blob:7", …)`）、自己存（`blob/v1` 的 `save`，或当 `image/v1` 的 `Source::Blob`）、用完 `release`。只收真的 png、jpg、webp、gif、bmp，一张最多 25 MB，存不了的由主程序在框下说明。测试用 `fake.paste_pictures(&page, "note", &[7])`。
- `.lines(最少, 最多)` 默认 2 到 8 行；`.history()`、`.autofocus()`、`.max_chars(…)`、`.disabled(…)`。

### 表单

```rust
form([Section {
    title: "通知".into(),
    rows: vec![
        Field::new("sound", "响一声", Control::Toggle(true)),
        Field::new("minutes", "间隔", Control::Number { value: 15.0, min: 1.0, max: 60.0, step: 1.0 }),
    ],
    ..Section::default()
}])
.on(Act::Form)
```

动作里 `cx.row()` 是改的那一行的 `key`，`cx.value()` 是新值。`Control` 还有 `Slider`、`Choice`、`Multi`、`Select`、`Text`、`Long`（多行文字）、`Shortcut`（录快捷键）、`List`、`Status`、`Button`，还有：

| 控件 | 是什么 | `cx.value()` |
|---|---|---|
| `Secret { kept, placeholder }` | 密钥框。读不回已经存的值，`kept` 只说“存过没有”；按回车才交 | 字符串，空串是清掉 |
| `Time { value }` | 时刻，`"09:30"` | `"时:分"`，空串是清掉 |
| `Date { value }` | 日期，带月历，`"2026-12-24"` | 同样写法，空串是清掉 |
| `Color { value }` | 颜色，色盘加输入框 | `"#RRGGBB"`，空串是清掉 |
| `Path { value, folder }` | 选文件（`folder` 为真是选文件夹），系统的选择框 | 用户选中的完整路径，空串是清掉 |
| `Switches { options, on, least }` | 一组开关，至少开着 `least` 个 | 开着的值的字符串数组 |
| `Weekdays { values }` | 选星期几 | 数字数组，1 是周一、7 是周日 |

`Path` 适合在表单里填一个文件或目录，主程序不替插件读文件。要记住配置，在清单的 `settings` 里用 `file` 或 `folder`。侧边栏里点「导入」多选文件，或点「另存为」选位置，见[用按钮打开系统文件选择框](#用按钮打开系统文件选择框)。

`Shortcut { value, trouble }` 交回的写法和 `hotkey/v1` 一样，空字符串是清掉了。被别的程序占了就把原因写进 `trouble`。自己注册了全局快捷键的插件，录键时要先撤掉，不然按到的键录不进来：

```rust
form(sections).on(Act::Form).listening(Act::Listening)
// Act::Listening：cx.row() 是哪一行，cx.value::<bool>() 是开始还是结束
```

表单里的文字框和数字框也是停手才交；打完立刻点按钮（表单里外都一样），字先到，按钮后到，同一个值不会交两次。

只是让用户配置插件的话，不用画表单：写在清单的 `settings` 里就有设置页。

### 列表

```rust
List::of("todos", self.todos.iter().map(|todo| {
    row_item(todo.id.as_str(), todo.title.as_str())
        .lead(icon("circle"))
        .meta(text("今天").tone(Tone::Dim))
        .trail(Button::icon_only("x", "删除").on(Act::Remove(todo.id.clone())))
        .on(Act::Open(todo.id.clone()))
}))
.empty(empty("没有待办"))
```

- 第一个参数是列表的 id，行的第一个参数是行的 id，都要唯一且不随顺序变。
- 岛上的页里只有一个列表，并且它直接放在最外层的 `column` 里时，列表长到面板剩下的高度，再多就在列表里滚，别的内容一直看得见。其他情形最高 360。
- 一行有：`.lead`（左边一块）、标题、`.meta`（第二行）、`.extra`（第三行）、`.trail`（右边）、`.below`（右边第二行）、`.button`（移上去才出现）、`.on`（点整行）。`.card(Tone::Plain)` 把这一行画成一张卡；要人处理的那几行换个语气，例如 `.card(Tone::Warn)`，边和底会带上颜色。
- 分组用 `.group(组 id, 标题, 行数)`，各组行数加起来等于总行数。组头标题后面默认写行数；要写别的接 `.group_badge(组 id, "50+")`，空字符串什么都不写。
- 行多时只报总数。用 `list("log", self.log.len() as u32)`，实现 `rows`，每次最多 60 行。总行数和页头都没变时，动作里调用 `cx.only_rows_changed(&surface, "log")`。可以更新几个列表，其他页不会跟着重画。旧的 `rows_changed` 仍允许自动重画。一次处理里同一页同时要求整页和列表时，只发整页请求。
- `.selection(Selection::Multi, Act::Picked)` 多选（`Selection::Single` 是单选）。选中一变就发这个动作，`cx.value()` 是选中的行 id 数组。
- `.sorts(Act::Moved)` 能在组里拖动排序。放下时 `cx.row()` 是拖的行，`cx.value()` 是现在排在它前面那一行的 id，排到组尾是 `null`。顺序要自己存，下次按新顺序给。
- `.digits(0)` 按 1–9 直接按行，参数是“1”对应第几行（从 0 起）。
- `.renames(Act::Renamed)` 能就地改名（F2，或行菜单里带 `.renames()` 的项）。改完时 `cx.row()` 是那一行，`cx.value::<String>()` 是新名字；自己改状态，不改就还是旧名字。没改字、按了 Esc 都不发。
- `.peeks(Act::Peek)` 能按住空格看一行。按住时发一次（`cx.value()` 是 `true`），松开或焦点离开再发一次（`false`），`cx.row()` 是那一行。看什么由插件画在页上。轻敲空格还是照常选或点这一行。
- `.crosses(Act::Moved)` 能在组之间拖（自带 `.sorts`）。这时 `cx.value::<Moved>()` 是 `{ group, before }`：放进哪一组、排在哪一行前面（组尾是 `None`）。
- 普通列表和宫格用 `.takes(Act::Dropped)` 收文件。多个列表可以共用一个动作。先看 `cx.list()`，再看 `cx.row()`。两个列表都能有 `editor`，行号只在各自的列表里唯一。多实例还要看 `cx.surface()` 里的实例号。普通表单也有 `row`，那是字段键，`cx.list()` 返回 `None`。
  - 落在图标或行上时，主程序能确认目标才给行号。空白、组头、空列表、未加载的行和过期画面都可能没有行号。旧主程序也可能省略它。此时 `cx.row()` 是 `None`，不要拿选中项来补。缺列表或收到陌生编号时不要猜落点。
  - `cx.value::<Vec<String>>()` 读出完整路径数组。Windows 和 macOS 用同一套消息。保留分隔符、顺序和重复项。主程序不替插件读文件。见[两个宫格共用一个动作](examples/drop-target/README.md)。
  - **假主程序**用 `fake.drop_files_on(&page, "dock", "editor", &paths)` 指定行，用原来的 `fake.drop_files(&page, "dock", &paths)` 模拟没有行号。前者只认本次渲染里该列表自带的行，行号为空、目标不存在或不收文件会 panic。它不拉取或缓存分页，不判断旧画面、鼠标坐标或系统路径是否有效。
  - 岛打开的页里有收文件的列表或收图的多行框，拖文件时岛留在那一页。松在列表外面，岛会交给页里第一个收文件的列表，不带行号。想让收起的岛也接文件，在清单的 `island.page/v2` 那一条加 `takes_files = true`。几个插件都写时用排在最前的页。
- 行上的 `.files([完整路径])` 让这一行能拖到别的程序里（资源管理器、聊天窗口），带走这些文件；相对路径和磁盘上没有的不带。多选时拖一行选中的，选中行的文件一起带走（按行要数据的长列表只算已经给过的行）。宫格的格子一样。
- `.on_dragged(Act::Gone)` 在带文件的行拖到别的程序里放下以后叫一次，`cx.value::<Vec<String>>()` 是这些行的 id。按 Esc 取消、放回浮屿自己的窗口、说不准放没放成，都不叫。对方是复制还是只要了路径不知道，所以别去删用户的文件。
- `.keys_from("search")` 让同一页上 `key` 是 `search` 的输入框带着这个列表走：光标留在框里，↑ ↓、翻页键和回车归列表（回车等于点那一行，框的 `.submit` 收不到），框空着时开了的数字键、按住空格看，还有 Home、End、Delete 也归列表，字一变回到第一行。这个框要写 `.send(SendWhen::Every)`：用停手交字时，字还没交出去就按的回车归框，不选行。宫格没有这个。

**双击一行**

```rust
row_item(file.id.as_str(), file.name.as_str()).on_double(Act::Open(file.id.clone()))
```

- `.on_double` 是双击整行（宫格是一格）做的事。`cx.list()`、`cx.row()` 和点整行时一样。
- 第一下照单击处理：选中、多选时打勾、行上的 `.on`。第二下只发 `on_double`，单击的事不会再做一遍；接着连点第三下不做事。单击那一下不会为了等第二下而变慢。
- 所以多选列表里双击一行，会打开它，同时它的勾变一次。`.on` 和 `.on_double` 都写时，双击是先 `on` 再 `on_double`。
- 行上没有 `.on` 时，回车也发 `on_double`；空格照旧是选中。带 Ctrl、Shift 的点击不算双击。
- 表格和时间线的行没有双击。
- **假主程序**用 `fake.double_tap(&page, "行 id")`：有 `on` 先发 `on`，再发 `on_double`。

**桌面组件整张收文件**

卡里有 `.takes(…)` 的列表或宫格时，文件拖到卡片任何地方松手（标题、留白、空状态）都收得到，卡片边框会亮起来。松在列表的某一行上照旧带行号；松在别处交给卡里第一个收文件的列表，不带行号。里面的控件自己收文件时（收图的多行框、表单里的选文件项）以它们为准。

卡里没有要列的东西时也放一个空列表，用 `.empty(…)` 写提示：

```rust
list("drop", 0).takes(Act::Dropped).empty(text("把文件拖到这里"))
```

清单不用改。Windows 和 macOS 一样；锁定的卡也收，开了鼠标穿透的卡收不到。卡片还在启动或插件没起来时不收。

**宫格**：同一种列表，一格一格地排。

```rust
list("shots", total).grid(Columns::Least(140.0)).look(Look::Picture).gap(Size::S).selection(Selection::Multi, Act::Picked)
```

`Columns::Count(4)` 固定几列，`Columns::Least(140.0)` 是一格至少多宽、能放几列放几列。`Look::Picture`（默认）把 `.lead` 当图铺满、标题在下面；`Look::Tile` 是图标加名字的格子。分组、选中、拖动、收文件、行菜单和按行要数据都照列表的；宫格里没有就地改名、展开子内容和组头的自定义计数。

**瀑布流**：一样宽、高低错落。

```rust
list("photos", self.photos.len() as u32).waterfall(Columns::Least(160.0), self.photos.iter().map(|photo| photo.width / photo.height))
```

- 第二个参数是每一行图片的宽除以高，要一次给齐，浮屿靠它先算出总高。图还是照 `rows` 按需给，`.lead(image(…))` 铺满整格。Node 写 `cells: { look: 'waterfall', columns: { least: 160 } }` 和 `ratios: [1.5, 0.7, …]`。
- 总放进当时最矮的那一列。比例在 0.34 到 3 之间，超出的按边界算，图会裁掉一点。
- 标题、第二行、第三行不画，标题仍要写，读屏念它。右上角的 `.trail`、按钮、多选、行菜单、拖出文件照常。
- 最多 5000 格，不能分组，不能拖动排序。
- 上下键沿着这一列走，左右键按顺序走。
- 老主程序画成普通宫格。`env.supports_feature("waterfall")` 能查。

### 菜单

```rust
menu("更多操作", [
    menu_item("wrap", "自动换行").checked(self.wrap).stays().on(Act::Wrap),
    menu_item("export", "导出").icon("download").shortcut("Ctrl+E").on(Act::Export),
])
.group("危险", [menu_item("clear", "全部清空").danger().disabled(self.is_empty()).on(Act::Clear)])
```

单独放在树里就是一个「更多」按钮，点开是这张菜单。`.label("排序")`、`.icon("arrow-up-down")`、`.size(Size::S)` 改按钮，`.search()` 在菜单里加搜索框。

- 项的 id 在整张菜单里（子页也算）不能重复，一张最多 100 项。
- 项上还有 `.hint("一行小字")`。子页：`menu_item("more", "移到").inside("", [项…])`，可以多次 `.inside` 分组。
- 能勾的项（`.checked(现在勾没勾)`）点了以后 `cx.value::<bool>()` 是该变成什么；不想点完就关接 `.stays()`。
- 页上菜单里的快捷键只在菜单开着时管用。

**列表行的菜单**：每一行自己挂，右键、Shift+F10、行上的「更多」打开。

```rust
row_item(clip.id.as_str(), clip.text.as_str()).menu(menu("", [
    menu_item("pin", "置顶").on(Act::Pin),
    menu_item("rename", "重命名").renames(),
    menu_item("delete", "删除").shortcut("Delete").danger().on(Act::Delete),
]))
```

鼠标移到行上时，`.button(…)` 和 `.menu(…)` 的「更多」会盖住右边的 `trail`。`trail` 里有能点的按钮时写 `.keeps(个数)` 把它们留住，悬停按钮用 `Button::icon_only`，宽的文字按钮还是会盖住。

- 点一项交回它的 `on`。说的是哪几行：`cx.value::<Vec<String>>()`（行 id，按列表里的顺序）；`cx.row()` 是第一个。右键没选中的行就只有那一行，右键选中的行是全部选中的。
- 选了好几行时弹的是排在最前面、挂了菜单的那一行的菜单，所以同一个列表里各行的项最好一样。
- 焦点在一行上时，项的快捷键直接管用。
- `.renames()` 的项不交 `on`，就地开始改名，走列表的 `.renames(…)`；列表没开就什么都不发生。
- 只要有一行挂了菜单，这个列表每一行都会有「更多」按钮，没挂菜单的那一行点了没反应。要么都挂，要么都不挂。

### 弹层

```rust
popover("标签", button("标签").icon("tag"), column([toggle("只看未读", self.unread).on(Act::Unread)]))
popover("作者", text(&author), text(&about)).hover().width(240)
popover("原图", image("assets/a.png", "缩略图").width(48), image("assets/a.png", "原图")).hold().centred()
```

三个参数：读屏名字（必填，同一排里靠它认）、点哪一块、里面放什么。默认点开，挂在旁边；`.hover()` 鼠标停一会儿开；`.hold()` 按住才开；`.centred()` 放在正中；`.width(…)` 默认 320。

- 开着没开着主程序记着，插件重画不会把它关掉；点外面、按 Esc 会关。插件不能自己开关它。
- 触发件是按钮、又是点开的，按钮自己的 `.on` 不会交回来。
- 里面放什么都行（列表行里的弹层除外：不能放列表）。在行里的弹层，里面的动作带着那一行。

### 按 Esc 先收自己的东西

```rust
let page = column([answer]);
if self.answer.is_some() { page.on_escape(Act::Clear) } else { page }
```

页面或小窗按 Esc 本来是收起岛、关掉小窗。写了 `.on_escape(动作)`，这一下就先交给插件，岛留着；动作和点按钮一样进 `act`，没有带的值。

- **有东西要先收时才写，没有就不写**，不然用户每次都要多按一下。
- 控件排在前面：框里的字、弹层、菜单、正在问“确定吗”的按钮先收，它们都不要了才轮到这个。
- 画一次只收一次。收了以后没画出新的样子，再按一次照样收起岛，所以插件留不住用户。
- 写了几个时用套得最里面的，一样深用后面的。列表行、弹层、预览里面写了不算；首页组件和横幅里写了没有用。
- 点岛外面、点收起、用快捷键收岛都不问插件。

### 放进面板底栏的一行

```rust
column([list, row([text("3 个等你"), text("9 个已完成")]).foot()])
```

面板最底下那条栏右边是锁和设置，左边空着。岛上的页把总数、状态这类一行说完的东西写成最外层 `column` 的最后一个子项，加 `.foot()`，就和那两个按钮并排，不另占一行。

- 先写要紧的。左边最多到正中的拖动条为止，放不下时，字、时间、图标和标签从后往前收起，按钮和菜单排在它们后面，一直留着。
- 横幅把面板挤得很矮时，整条底栏先不画，连同这一行。别把唯一的入口放在这里。
- 页放在侧边翼里、或者浮屿旧到不认识它时，这一行照旧画在页的末尾，不用另写一份。
- 只认最外层 `column` 的直接子项，写了几个用最后一个。首页组件、小窗和设置里写了没有用。

### 提示条

页面底下冒出来的一句话，常用来「先删了，给几秒反悔」。它是树里的一个节点，**状态里有这回事就画出来，没了就别画**：

```rust
if let Some(gone) = &self.pending {
    page = page.push(toast(format!("delete-{}", gone.id), "删掉了 1 条").undo(Act::Restore).gone(Act::Commit).seconds(6));
}
```

- 参数是编号和一句话。`.undo(动作)` 才有撤销按钮，`.label("恢复")` 换按钮上的字；`.gone(动作)` 是时间到了或用户关掉了，**到这时才真的删**。两个动作的 `cx.value::<String>()` 都是编号。
- 还有 `.seconds(…)`（默认 4）、`.tone(Tone::Danger)`、`.icon("trash-2")`。
- 节点要一直放着，直到收到撤销或走了的回话。中途从树里拿掉（换了标签页没画它也算）就直接收回，两个动作都不发。
- 每件事用自己的编号。回过话的提示条留在树里也不会再冒出来。
- 不占排版位置；同时最多三条，多的排队。不能放在列表的行里。
- 只在岛的页面上显示。收起条、横幅里放了不会显示；页面没打开过时由命令或订阅触发的事，要到页面画出来才冒。

### 数字和进度

```rust
metric(self.count).unit("次").caption("今天")
Metric::of(Figure::Time(Clock::Countdown(until)))
progress("进度", Amount::Value(0.4))
progress("专注", Amount::Span { from, until }).ring().center(Figure::Time(Clock::Countdown(until)))
```

`Amount::Value` 是 0 到 1；`Span` 从一个时刻走到另一个，主程序自己走。

### 表格

```rust
table("apps", [
    table_column("name", "名字").sorts().share(2.0),
    table_column("memory", "内存").end().sorts().fixed(96.0),
])
.rows(self.apps.iter().map(|app| {
    table_row(app.id.as_str(), [TableCell::from(app.name.as_str()), TableCell::number(format!("{} MB", app.memory), app.memory as f64)])
        .on(Act::Open(app.id.clone()))
}))
.sort("memory", true)
.picks(Act::Picked)
.on_sort(Act::Sorted)
```

- 一格可以是字、带排序用数字的字（`TableCell::number`），或者一个节点（`.node(button("停"))`，这时 `text` 只用来排序和读屏）。节点里不能放列表、表格、时间线、表单、输入框、看图框、弹层、提示条和预览。
- 列：`.end()` / `.center()` 对齐，`.fixed(宽)` / `.share(份数)`，`.least(宽)`，`.sorts()` 点表头能排。`.totals([…])` 是钉在底下的合计行。
- 排序是主程序做的。`.on_sort` 告诉你用户点了哪列（`cx.value::<Sort>()`）；你给的 `.sort` 没变时保留用户的选择。
- `.picks(动作)` 能选一行，`cx.value::<Vec<String>>()` 是选中的行 id。行的 `.on` 是按这一行，`cx.row()` 是行 id。
- `.on_width(动作)` 是拖完列宽（`cx.value::<Resized>()`，双击列边恢复默认时 `wide` 是 `None`）。要记住就存下来，下次用 `.wide(宽)` 给回去。
- 一张表最多 1000 行，全部随树一起发，没有按行要数据。高度超过页面时自己滚。

### 时间线

```rust
timeline("today", self.events.iter().map(|event| {
    moment(event.id.as_str(), event.start_ms, event.title.as_str())
        .until(event.end_ms)
        .meta(text(event.place.as_str()).dim())
        .button(button("完成").on(Act::Done(event.id.clone())))
        .on(Act::Open(event.id.clone()))
}))
.empty(empty("今天没事"))
```

- 时刻是毫秒。默认按天分组、画一条“现在”的线；`.ungrouped()`、`.hide_now()` 关掉。`.all_day()` 是全天，`.tone(…)` 改点的颜色，`.inside(节点)` 是展开在下面的内容。
- 动作里 `cx.row()` 是那一条的 id。
- 内容一变，时间线会滚回顶上。每一条算进整棵树的 500 个节点。

### 月历

```rust
calendar("日程")
    .selected(&self.day)
    .notes(self.days.iter().map(|day| day_note(&day.date, day.name.as_str()).mark(DayMark::Rest).dot(Tone::Accent)))
    .week_start(WeekStart::Monday)
    .on_pick(Act::Day)
    .on_turn(Act::Month)
```

- 日子写成 `"2026-12-24"`，月写成 `"2026-12"`。`on_pick` 的 `cx.value::<String>()` 是日子，`on_turn` 的是翻到的月，这时可以按需取那个月的备注。
- 翻到哪个月主程序记着；你改了 `.month` 或 `.selected` 到别的月它才跟着换。
- `.weeks()` 显示周数，`.compact()` 不画备注文字（放进弹层时用），`.between(从, 到)` 之外的日子点不了。

### 画布

```rust
canvas("日出", 300, 120, [
    CanvasOp::Circle { center: (150.0, 80.0), radius: 20.0, tone: Tone::Warn },
]).on(Act::Pick)
```

- 左上角是原点。宽高各 1 到 4096，最多 512 条指令。窄窗口等比缩小。每次交完整一帧，重画前连交几次只画最后一帧。
- `Line` 画线，`Rect` 和 `Circle` 填色。`Path` 连点，线宽 0 就闭合填色，全部路径共用 4096 个点。线宽最多 128。坐标绝对值不超过 4096。
- `Text` 放一行字，最多 1024 字节，字号 1 到 256。`Image` 用包内路径、数据目录或 blob，一帧最多 16 张。`Gradient` 画双色渐变。`area` 按左、上、宽、高写。`Clip` 和 `Restore` 成对，最多套 8 层。
- 自己的颜色用 `.colored(Color::new(0x6a11cb), [指令…])`，接着画的这几条都用它。渐变用 `.washed(从, 到, [指令…])`。Node 写 `tints: [{ from: 0, until: 2, color: view.color('#6a11cb') }]`，数的是第几条指令，不含 `until`。
- 只让几条动，用 `.moving(CanvasMove { … }, [指令…])`，最多 32 段，`key` 各不相同。Node 写 `parts: [{ from: 0, until: 2, motion: { key, from, to, millis } }]`。
- `.motion(CanvasMove { key, from, to, millis })` 让主程序平移，换 key 重播。减少动态时直接到终点。
- `cx.value::<CanvasPoint>()` 取原画布坐标 `x`、`y` 和 `phase`，点击是 `click`，拖动依次是 `start`、`drag`、`end`；按 Esc 或窗口失焦打断时，没有 `end`，改发一次 `cancel`，插件丢掉这一笔。方向键移动，回车点击，Shift 加方向键拖动。Node 插件用 `view.canvas({ name, width, height, ops, on: view.action('pick') })`，指令用 `kind` 区分，点写成 `[x, y]`。

### 图表

```rust
chart("占用", ChartKind::Area)
    .series(series("CPU", self.cpu.iter().copied()))
    .series(series("内存", self.memory.iter().copied()))
    .labels(self.times.clone())
    .range(Some(0.0), Some(100.0))
    .unit("%")
    .on_pick(Act::Point)
```

- 种类：`Line`、`Area`、`Bars`、`Spark`（迷你线，没坐标）、`Heat`（按天的格子图：第一组数据是每天一个，配 `.first_day("2026-01-01")`）、`Share`（占比条：每组数据是一份，取它的和）。
- 名字必填（读屏用），`.summary(…)` 补一句结论。缺的点给 `None`。`.reference(ref_line(80.0, "上限"))` 画参考线，`.stacked()`、`.no_axes()`、`.legend(…)`、`.height(…)`、`.digits(…)`、`.prefix(…)`。
- `on_pick` 的 `cx.value::<usize>()` 是第几个点。

### 波形

```rust
waveform("录音", Sound::Levels(self.levels.clone())).style(WaveStyle::Trace)
```

音量是 0 到 1。`Bars(根数)`、`Wave`、`Trace`（默认）。`Sound::Live(通道)` 是给跟着声音动的波形留的，插件现在还发不了活数据，见第 16 节。

### 带时间的文字

歌词、字幕、朗读稿：一句一句带开始毫秒，主程序跟着进度高亮、滚动。

```rust
timed_text("歌词", self.lines.iter().map(|line| timed_line(line.from_ms, line.text.as_str())), Playhead::Walking { millis: self.at_ms, at: self.sampled_ms, rate: 1.0 })
    .rows(3)
    .on_pick(Act::Seek)
    .on_now(Act::Line)
```

- 进度：`Playhead::At(毫秒)` 是停在那儿；`Walking { millis, at, rate }` 是“在 `at` 这个时刻（`cx.now_ms()`）读到了第 `millis` 毫秒，按 `rate` 倍速往下走”，主程序自己走，不用每帧发。暂停、跳转、变速时重新给一次。
- 逐字高亮用 `TimedLine::of_words([timed_word("一", 0, 300), …])`，`.translation(…)` 是译文。
- `.rows(n)` 是显示几行的滚动版，不写是单行。`.offset(毫秒)`、`.fill(TimedFill::Words)`、`.even()`、`.center()`、`.untranslated()`、`.lead("♪")`。
- `on_pick` 的 `cx.value::<u64>()` 是那一句开始的毫秒；`on_now` 在换句时给 `TimedNow`（`Before`、`Line(第几句)`、`Gap`、`Over`）。
- 唱过的字怎么画另给一份 `.look(…)`，页面上的走字和收起条上的那一句共用：

```rust
sung_look().color(0xff8fab).cover(format!("blob:{}", self.cover)).dim(45).glow(true).follow(false)
```

  - `color` 是 `0xRRGGBB`；`cover` 是一张位图（写法同图标里的图片），主程序从里面挑最鲜艳的色相。两样都填听 `color`；图里没有鲜艳的颜色、读不出时照 `tone`。和底色太近时主程序保住色相、调深浅。换图的空当沿用上一张的颜色。
  - `dim` 是没唱到的字按正文颜色的百分之几画（15 到 80），0 是默认。高对比度下不认。
  - `glow` 给唱过的字一圈柔光，不增加重画。
  - `follow(false)`：一行放不下时不跟着滚。开了“减少动画”本来就不滚。
  - 旧的插件包没有这几项，照原样画。

### 缩小预览

```rust
preview("岛的样子", 640, 120, column([…])).most(0.6)
```

把一段界面按给定的设计尺寸画好再缩小放进来，整个当一张图（名字必填）。里面的东西点不动、不发任何动作，也不能放列表、表格、时间线、输入框、表单、弹层这些带自己状态的节点。`.most(0.6)` 是最多占可用宽度的几成。它只画节点，不读文件。

### 画不出来的情况

超过任何一条，整棵树不画（测试里直接失败）：500 个节点、12 层、同一棵树里列表、对话或输入框（单行多行算一起）或提示条 id 重复、同一组选项或行或标签或菜单项 id 重复、一张菜单超过 100 项、列表的行里又放列表或提示条、能点的东西没有名字（图片、弹层、菜单项、提示条的字、月历、图表、带时间的文字、预览也要填）、表格超过 1000 行、把上面各节写明不能放的节点放了进去、列表行里放表格、对话或时间线。树写成 JSON 最多 256 KB，列表最多 10 万行。

## 5. 放在哪：页、收起条、横幅、首页组件

清单的 `points` 里写插件往哪放东西，每条要有 `kind`、`id`、`title = { zh, en }`。**没写进 `points` 的放不上去。**

```toml
points = [
  { kind = "island.page/v2", id = "main", title = { zh = "喝水", en = "Water" }, height = 360 },
  { kind = "island.collapsed/v2", id = "cups", title = { zh = "杯数", en = "Cups" } },
  { kind = "island.banner/v2", id = "remind", title = { zh = "喝水提醒", en = "Drink reminder" } },
]
```

先看四种常用接入点。悬停卡、岛下浮条、托盘卡和侧边翼见本节后面，插件窗口见第 6 节。`settings.page/v2` 见[自画设置块](#自画设置块)。

| 接入点 | 怎么放 | 每个插件最多 |
|---|---|---|
| `island.page/v2` | `view` 返回内容。`height` 是默认高度 | 2 页 |
| `island.header/v2` | `view` 返回页头按钮；`pages` 指定出现在哪几页，省略则不限页 | 1 个 |
| `island.collapsed/v2` | `cx.trail(id, &trail)` | 2 项 |
| `island.banner/v2` | `cx.banner(id, &banner)` | 声明数不限，同时最多保留 50 个不同的 id |
| `widget/v2` | `view` 返回内容，见「首页组件」 | 8 个 |

安装时检查页面、收起条项目和首页组件的声明数量。横幅在运行时按当前保留的 id 计数。用同一个 id 更新内容，不多占名额。

有两页时，`view` 里看 `surface.id` 分开画。

收起条项目和横幅放上去之后归主程序管：

- 插件闲着被收起来后它们**还在**。文字不会再更新（`time`、`progress` 照走），点它会把插件叫起来。
- 浮屿重启后就没有了，要在 `start` 里按状态重新放；没东西可放时调 `cx.hide_trail(id)`，免得上一轮放的还挂着。
- 用户关掉插件时一起撤掉。

### 收起条项目

```rust
let trail = Trail::new()
    .with_icon(Some(IconSource::Name("glass-water".into())))
    .with_text(format!("{}", self.cups))
    .with_name(cx.t("bar.name").to_owned())
    .with_level(Level::Ambient);
cx.trail("cups", &trail);
```

- `name` 是读屏名字和悬停提示，要写。
- 能显示 `text`、`time: Some(Clock)`、`progress: Some(Amount)`、`tone`、`side`。
- `level`：`Ambient`（天气一类）、`Active`（正在进行，默认）、`Urgent`（等用户处理）。
- `on` 空着时点它打开插件的第一页；填 `Action::of(&Act::X)` 就交回这个动作。
- 要撤掉用 `cx.hide_trail(id)`。
- 歌词一类跟着进度走的一句，另填 `sung: Some(Sung { line, playhead, fill, look: SungLook::default() })`：主程序自己逐字点亮、长句自己滚。只在换句、暂停、拖动、换速度时再放一次。`text` 照旧填同一句。`look` 见第 4 节“带时间的文字”。
- `center: true` 让这一项默认待在收起条中间（`side` 不认）。用户自己摆过位置的照用户的。

### 悬停卡

鼠标停在收起的岛上时长出的一张小卡，每个插件最多 1 张。`points` 里写一条 `island.hover/v2`，再放内容：

```rust
let hover = Hover::new()
    .with_title(song.title.clone())
    .with_body(song.artist.clone())
    .with_cover(song.cover.clone());
cx.hover("now", &hover);
```

- `buttons` 最多 2 个；`on` 空着时点卡片打开插件的页。几家都有时轮着显示，`Level::Urgent` 的在前。
- 撤掉用 `cx.hide_hover(id)`，测试里用 `fake.hover(id)` 读。

### 横幅

```rust
let banner = Banner::new()
    .with_title(cx.t("remind.title").to_owned())
    .with_body(cx.t("remind.body").to_owned())
    .with_icon(Some(IconSource::Name("glass-water".into())))
    .with_buttons(vec![button(cx.t("remind.done")).on(Act::Drank)])
    .with_ttl_ms(8_000);
cx.banner("remind", &banner);
```

- 同一个 `id` 再放一次就是改它。`ttl_ms` 是多久后自己收走，0 用默认。用户点了按钮要撤掉就调 `cx.hide_banner(id)`。
- 有期限的事写 `with_expires_ms(时间戳)`：用户开了「快到期时涨水」，最后两分钟岛里的水慢慢涨满。只对等用户处理的（`Urgent` 又能回答的）有用，到期后要做什么还是插件自己管。
- 用户刚动手的结果（译文、复制好了）写 `with_near_pointer(true)`，会直接出现在鼠标旁边，4 秒，给了 `ttl_ms` 就照它，最多 8 秒。不占岛、不计打断次数。带按钮或 `content` 的、用户 10 秒没碰键盘鼠标的、用户给这类提醒另选了样子的，照平常的样子出来。先给用户一个选项，别默认打开。
- 等用户处理的事知道在哪个窗口里，写 `with_window(编号)`，编号是 `windows/v1` 的 `Window::id`。用户给这类提醒选了「贴在窗口上」时，它会贴到那个窗口上。认不准就不写，会改成挂在岛下。会话在哪个窗口用 `terminals/v1` 的 `window` 问；先放横幅，问到了再用同一个 `id` 放一次。
- `content: Some(Box::new(节点))` 可以放一根滑条或进度条；要更新内容就重新 `cx.banner`。
- 点横幅本身：写了 `on` 就把这个动作交回来，没写就打开插件的第一页，没有页的点不动。点完横幅收走，`why` 是 `Acted`；等用户回答的只打开，不收走，也不算回答：`Urgent` 又带按钮的，或者有按钮标了危险、要等一会或要读完才能按的。点按钮和 `content` 里的控件不算点横幅。
- 横幅没了会调 `banner_closed(id, why, cx)`。`why` 是 `fuyu_plugin::Closed`：`Dismissed` 用户点了叉，`Expired` 到时间，`Acted` 按了上面的按钮（按钮的动作另外送到），`Withdrawn` 插件自己收的或插件停用，`HandedBack` 要用户回答但开着勿扰。同一个 `id` 再放一次是改它，不算没了。插件正收着的时候，只有用户点叉会把它叫起来。测试里用 `fake.close_banner(id, Closed::Dismissed)`。

主程序给每次新发或更新的横幅分配修订号。同一次运行里，插件在后台重复发送同一 id 的相同内容时，主程序沿用原修订号。用 `banner_delivery` 收去向，关闭原因仍在 `banner_closed` 里收。示例放在 `impl Plugin` 里。

```rust
fn banner_delivery(&mut self, id: &str, state: fuyu_plugin::DeliveryState, cx: &mut Cx<Self::Act>) {
    use fuyu_plugin::DeliveryState::{Queued, Shown, Unavailable};
    let Some(revision) = cx.delivery_revision() else { return };
    let message = match state {
        Queued => "还在排队",
        Shown => "已显示",
        Unavailable => "这次显示不了",
        _ => return,
    };
    eprintln!("{id} #{revision} {message}");
}
```

- `Queued` 后可能再来同一修订号的 `Shown`。排队时可以撤回。更新同名横幅后，只认最新一次。未送达就被更新的旧内容会收到 `Unavailable`。
- `Shown` 表示岛已展示，或系统确认展示。用户有没有读、有没有按按钮，要另看动作和关闭事件。
- 无处显示或请求被拒时，收到 `Unavailable` 后自行决定怎么办。要用户答复的横幅交还时还会收到 `Closed::HandedBack`。不要因为排队就另发系统通知。
- Node 插件用 `bannerDelivery(state, id, delivery, cx)` 读 `cx.deliveryRevision`，值为 `bigint`。结果是 `shown`、`queued` 或 `unavailable`。撤回用 `cx.hideBanner(id)`。假主程序用 `deliver_banner(id, revision, state)` 或 `deliverBanner(id, revision, state)`。

### 岛下浮条

岛下面多出的一行，给收起条放不下的歌词、待办，选中文字的译文。`points` 里写一条 `island.line/v2`（每个插件最多 2 条），再放内容：

```rust
let line = Line::new().with_spans(vec![Span::new(translated)]);
cx.put_line("peek", &line);
```

- 最多 6 小段、合起来 64 字。还能写 `icon`、`level`、`ttl_ms`；`on` 空着时点它打开插件的页。
- 同一个 `id` 再放一次就是改它，`cx.remove_line(id)` 撤掉。测试里用 `fake.line(id)` 读。

### 托盘卡

左键点托盘图标（Mac 是菜单栏图标）弹出的卡片里，插件自己的一块。每个插件最多 1 张，同时最多显示 4 张。`points` 里写一条，`view` 里看 `surface.point == Point::Tray` 画：

```toml
{ kind = "tray.card/v2", id = "tray", title = { zh = "正在播放", en = "Now playing" } }
```

- 默认不显示，用户在设置的「托盘」页打开。清单要写中英文 `title`。
- 宽 302，最高 232，再高就在里面滚。画法、动作、`visible` 和页面一样；卡片关着时不会来要界面，别为它定时刷新。
- 只想在托盘里放一个动作，用命令的 `in_tray = true`（第 6 节），不用画卡。

### 侧边翼

屏幕左右边上拉开的抽屉。用户在设置的「侧边翼」页打开，再把页放过去，默认关。

- 岛的页（`island.page/v2`）不用改就能放过去，动作、`visible` 都一样。`env.frame()` 是抽屉里能画的大小，和岛上不同，别写死宽度。
- 页内按钮要选文件、目录或保存位置，见[系统文件选择框](#用按钮打开系统文件选择框)。
- 想在图标条上放一个按钮，`points` 里写一条，`command` 是自己 `commands` 里的 id，点了就执行它。每个插件最多 4 个，所有插件一共显示 6 个。没写 `command` 或对不上的不显示。

```toml
{ kind = "side-dock.action/v2", id = "drink", title = { zh = "喝一杯", en = "Drink" }, icon = "droplet", command = "drink" }
```

#### 运行中增减和换样子

```rust
use fuyu_api::WingAction;
use fuyu_view::Tone;

cx.wing_action("timer", &WingAction::new("暂停", "pause", "toggle").with_active(true).with_tone(Tone::Good));
cx.remove_wing_action("timer");
```

- `id` 和清单里那条相同是改它，空着的 `name`、`icon`、`command` 照清单；`with_hidden(true)` 把清单里那个收起来。`remove_wing_action` 只撤掉你放的这一层。
- 清单里没有的 `id` 是新增，清单里不用写接入点。`command` 仍要在清单 `commands` 里，`name` 要填，`icon` 空着用插件图标。
- 每个插件最多放 4 个 `id`，侧翼上每个插件仍最多显示 4 个、一共 6 个。清单里的在前，新增的按 `id` 排。
- 插件重启后要在 `start` 里重新放。插件停用或坏了，按钮一起消失。
- `tone` 给图标上色；收起的把手上那个点跟着最急的一个走（`Danger`、`Warn`、`Info`、`Good`、`Accent`）。
- 按下时命令用 `cx.value()` 读到 `{"edge": "left" 或 "right", "id": "timer"}`。没用过 `wing_action` 的清单按钮和以前一样没有值；想要值就在那条 `points` 里加 `edge = true`。命令是开独立窗口的（`command` 对应一个窗口）收不到这个值。
- 用户按着的时候按钮被换了图标、名字或命令，或被撤掉，松手什么都不做。只改 `tone`、`active` 不算换。
- Windows 和 Mac 一样；Mac 版还没在真机上看过。
- 假宿主：`host.wing_action(id)` 看放了什么，`host.press_wing(id, "left")` 按一下。

### 收起条正中

收起的岛中间放一小块自己画的东西，例如图案或一个小读数。只用来看。`points` 里写一条，每个插件最多 1 条：

```toml
points = [{ kind = "island.center/v2", id = "center", title = { zh = "中心图案", en = "Center pattern" } }]
```

内容和页一样由 `view` 画，看 `surface.point == Point::Center` 分开画。状态变了主程序会重新要。

```rust
if surface.point == Point::Center {
    return text(self.count.to_string()).into();
}
```

- 最高 26，宽过 200 的裁掉。返回空的 `row([])` 就不占位置。
- 几个插件都声明了时只取排在最前的一个，其余的不会调 `view`。
- 放不下时让位，不会挤掉用户的收起条项目或把它们挤进“更多”。旁边有浮条时按收起条规矩挪到右边，屏幕有刘海时挪到刘海旁的一侧。
- 岛竖着贴在屏幕侧边时不显示。Windows 和 Mac 一样，Mac 版还没在真机上看过。
- 假宿主：`fake.render(&Surface::new(Point::Center, "center"))`。

### 引导步骤

插件装好后要用户先做一件事（连账号、装钩子），在首页放一步。内置引导走完、默认插件装完后，首页逐张显示还没点过的步骤。`points` 里写，每个插件最多 2 条：

```toml
points = [{ kind = "onboarding.step/v1", id = "setup", title = { zh = "连接邮箱", en = "Connect mail" } }]
```

```rust
if surface.point == Point::Onboarding {
    return column([
        Node::from(text("填上账号就能收信")),
        button("连接").on(Act::Connect).into(),
    ])
    .into();
}
```

- 卡片的标题用清单里的 `title`，下面是插件名，再下面是你画的内容，最高 360。
- “下一步 / 完成”按钮是主程序的。用户点过就记住，重装插件也不再出现。
- 没有单独的完成回调。这一步离开屏幕时 `visible` 收到 `false`，切走首页也一样。
- 已经装了插件的老用户，新版本里新出现的步骤也会看到一次。
- 假宿主：`fake.render(&Surface::new(Point::Onboarding, "setup"))`，按钮照常用 `fake.click`。

### 首页组件

首页和桌面上用户自己摆的小卡片，两处画的是同一个组件。桌面上的卡片平时不抢键盘，用户点到输入框才拿，点别处、按 Esc 或切到别的程序就还回去；`autofocus` 只在用户刚点过这张卡片时管用。`points` 里写一条 `widget/v2`，`view` 里看 `surface.point == Point::Widget` 和 `surface.id` 分开画。

```toml
{ kind = "widget/v2", id = "cups", title = { zh = "杯数", en = "Cups" }, sizes = ["s", "m"], settings = true }
```

- `sizes` 是支持的大小：`s`（1×1）、`m`（2×1）、`l`（2×2）、`w`（4×1）。不写是四种都行。写了别的字，包装不上。
- `settings = true` 时组件的菜单里有「组件设置」，打开插件的设置页。
- `env.frame()` 的宽高是卡片里面能画的大小（1×1 是 96×98），整体缩放由主程序做。放不下的部分被裁掉。
- 同一组件摆多份时，用 `env.widget_instance()` 分清每一份。`env.frame().widget` 里有 `instance`、`place`、`size`、`config` 和 `revision`。改这份配置用 `cx.update_widget(instance, revision, patch)`。版本对不上就不写。

#### 每张卡单独设置

清单里在 `settings = true` 旁边再加 `card_settings = true`，卡片菜单的「组件设置」就打开一个只管这一张卡的小窗，不再跳插件设置页。首页卡和桌面卡都一样。

```toml
{ kind = "widget/v2", id = "cups", title = { zh = "杯数", en = "Cups" }, settings = true, card_settings = true }
```

小窗画的是 `point` 为 `Point::Settings`、`id` 为组件 id、带实例号的那一块。和插件设置页里的画面靠有没有实例号区分。`env.frame().widget` 是这张卡的配置和版本，保存照旧用 `cx.update_widget`：

```rust
fn view(&self, surface: &Surface, env: &Env) -> Node {
    if surface.point == Point::Settings && surface.instance.is_some() {
        let Some(widget) = env.frame().widget else { return text("—").into() };
        let city = widget.config.get("city").and_then(|city| city.as_str()).unwrap_or_default();
        return input("city", "城市").value(city).submit(Act::City).into();
    }
    text("…").into()
}

fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
    match act {
        Act::City => {
            let Some(widget) = cx.frame().widget else { return };
            let city = cx.value::<String>().unwrap_or_default();
            cx.update_widget(&widget.instance, widget.revision, [("city".to_owned(), city.into())].into());
        }
    }
}
```

- 页面、按钮、列表取行、`cx.redraw` 和插件设置页一样用。
- 配置一变小窗自动重画；卡被删掉、桌面组件关掉或插件被停用、换包时小窗自己关掉。
- 浮屿版本太旧时这个键没人认，仍打开插件设置页。旧版 SDK 编的插件画不出这一页，加这个键前先升级 SDK。
- 测试用 `render_with_frame`，界面写 `Surface::new(Point::Settings, "cups").with_instance(Some("desktop/1".into()))`，`frame.widget` 的 `instance` 要对得上。

#### 插件自己把组件放上桌面、拿下来

插件的设置页里放「添加到桌面」按钮，或在页面上列出自己摆了哪几张卡，用 `island/v1` 的三个方法。`fuyu.uses` 里要有 `island/v1`。

在按钮的 `act` 里调，结果用 `Act::Cards` 带回来。

```rust
use fuyu_contracts_island::{AddWidget, IslandV1, RemoveWidget};

let island = cx.service::<IslandV1>();
cx.run(async move {
    island.add_widget(Caller::default(), AddWidget::new("cups".into())).await?;
    island.list_widgets(Caller::default(), ()).await
}, Act::Cards);
```

拿掉一张用 `island.remove_widget(Caller::default(), RemoveWidget::new(card.instance))`，`card` 是 `list_widgets` 给的那一张。

- 只看得到、动得了自己的组件。`widget` 填清单里 `widget/v2` 的 id。
- `instance` 就是组件画面的 `env.widget_instance()`（形如 `desktop/3`），两边对得上。`configured` 为真表示这张卡上有改过的设置（含点穿）。
- 增加和移除都要用户刚点过，否则回 `unsupported`。在按钮的 `act` 里发起。
- 有设置的卡，移除前浮屿会弹窗问用户，用户不同意回 `cancelled`。框里默认选「否」。调用最多等 30 秒，超时后框自己收起，卡保持原样。弹着一个框时再移除回 `busy`。
- 桌面组件总开关关着时增加回 `not-ready`，先让用户去打开。桌面最多 48 张卡，满了回 `too-large`。
- 只管桌面，首页上的卡片不在这里。没有「变了」事件，要跟踪就重新 `list_widgets`。
- 测试里 `FakeIsland` 能模拟：`configure_widget(instance)` 当作用户改过设置，`keep_widgets()` 让假用户不同意。

Plugins can list, add and remove their own desktop cards with `island/v1`. Adding and removing need a user press; Fuyu asks the user before removing a card that has settings.

## 6. 命令和快捷键

```toml
commands = [
  { id = "drink", title = { zh = "记一杯", en = "Log a cup" }, key = "Ctrl+Alt+D" },
  { id = "quote", title = { zh = "摘一句", en = "Quote" }, key = "Ctrl+Alt+Q", takes_selection = true, only_in = ["chrome", "msedge"] },
]
```

`key` 是默认快捷键。macOS 上要换一个默认键时加 `mac_key`（例如 `mac_key = "Ctrl+Alt+Cmd+Space"`），别的系统不看它；用户自己设过的键始终优先。

```rust
use fuyu_system_input::selection::Selection;

fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
    match command {
        "drink" => cx.post(Act::Drank),
        "quote" => match cx.value::<Selection>() {
            Some(Selection::Text { text, .. }) => self.quotes.push(text),
            _ => self.problem = "没取到选中的文字".into(),
        },
        _ => {}
    }
}
```

`key` 是默认的全局快捷键，用户能改。除了功能键、`PrintScreen`、`Pause`，必须带修饰键。两个插件要同一个键时归先装的。

要按下就打开岛，加 `opens_island = true`，再用 `view = "<页的 id>"` 说开哪一页，不写就是第一页。岛先打开，`command` 随后照样会被调到。

自己决定什么时候开，用 `island/v1`（包 `fuyu-contracts-island`）：`open(Open { page })` 填自己的页 id，或 `<插件>/<页>`；`close(())` 收起。只有用户动过手引出来的打开才会抢键盘。测试用 `FakeIsland`，`asked()` 看要过哪些页。

同一个服务还能打开设置窗口。用户操作里调 `island.settings(Caller::default(), Settings::new()).await` 打开自己的设置。要打开别的插件的设置，把请求换成 `Settings::new().with_plugin("@fuyu/ai-services".into())`。测试用 `settings_asked()` 看顺序。关自己的窗口用下文的 `close_window`。

页里有事没做完（比如字写到一半）就 `hold(Hold { page, held: true })`：停在这一页时鼠标移开、切去别的程序，岛都不收，页头出一个「收起」给用户自己收；做完 `held: false`，插件停了也自动解除。`page` 填自己的页 id，空串是第一页。测试用 `held()` 看。

有事在进行（在放歌、有进行中的待办）就 `stay(Stay { on: true })`：岛闲着时不自动贴边收起；不会把已经收起的岛叫出来，用户自己收照样收。完了 `on: false`，插件停了也自动解除。测试用 `stays()` 看。

### 自己的窗口

用 `FUYU plugin docs island` 查。换成 `island/v1`、`Island` 或 `IslandV1` 也行。查清单接入点用 `FUYU plugin docs plugin-window/v1`。这套接口只管自己插件的窗口。

把下面的字段合进 Rust 的 `[package.metadata.fuyu]`。Node 在 `package.json` 的 `fuyu` 里写[同名的 JSON 字段](node/GUIDE.md#自己的窗口)。保留原有的岛页和按钮。

```toml
uses = ["island/v1"]
points = [
  { kind = "plugin-window/v1", id = "doc", title = { zh = "文档", en = "Document" } },
]
```

#### 一份声明开两扇窗

用户点岛页按钮时，在 `act` 里执行下面一段。先开默认的 `doc`，再开 `doc#two`。重复请求会唤起同一份。打开时 `window` 只填清单 id，不能带 `#`。`instance` 可省，填了就用 1 到 64 个 ASCII 字母、数字、短横线或下划线。

**Rust 插件**依赖 `fuyu-contracts-island`。从[包根](contracts/island/src/lib.rs#L12)取 `IslandV1`，`cx.service` 返回的服务实现了 [`Island`](contracts/island/src/protocol.rs#L39)。默认窗口用 `OpenWindow::new`，具名窗口用 `OpenInstance`。下面用 `cx.send`，失败会记日志。

```rust
use fuyu_contracts_island::{IslandV1, OpenInstance, OpenWindow};
use fuyu_plugin::api::Caller;

let island = cx.service::<IslandV1>();
cx.send(async move {
    island.open_window(Caller::default(), OpenWindow::new("doc".into())).await?;
    let second = OpenInstance { window: "doc".into(), instance: Some("two".into()), at: None };
    island.open_instance(Caller::default(), second).await
});
```

**Node 插件**在文件顶部加 `import { IslandV1 } from '@fuyu-app/plugin'`。两次都调 [`open_window`](node/generated/services.d.ts#L81)。生命周期回调保持同步。

```ts
const island = cx.service(IslandV1)
async function openBoth() {
  await island.open_window({ window: 'doc' })
  await island.open_window({ window: 'doc', instance: 'two' })
}
cx.run(openBoth(), () => undefined)
```

画窗口时，Rust 看 `surface.point == Point::Window`，Node 从 `@fuyu-app/plugin` 导入 `points`，看 `surface.point === points.Window`。两边都用 `surface.id` 区分 `doc` 和 `doc#two`，按这个编号分别保存草稿。Rust 可以在调用 `open_instance` 前用 `second.id()` 取完整编号。

#### 只改第二扇窗

先在 `start` 订阅，再查一次列表。每次查询或修改都从当前 `cx` 取 `island`。在 `act` 里按编号处理变动，用查询结果刷新列表。

- Rust 从 `fuyu_contracts_island` 再引入 `UpdateWindow`、`WindowBounds`、`WindowInfo` 和 `CloseWindow`。给 `Act` 加 `Changed(WindowInfo)` 和 `Listed(Result<Vec<WindowInfo>, fuyu_plugin::Failure>)`。
- Node 用 `import type { Contracts } from '@fuyu-app/plugin'` 和 `type Info = Contracts.IslandWindowsWindowInfo`。给动作类型加上 `{ changed: Info } | { listed: Info[] } | { error: string }`。

| 操作 | Rust 插件 | Node 插件 |
|---|---|---|
| 订阅 | `let watch = cx.watch(IslandV1::window_changed(), (), Act::Changed);` | `const off = cx.watch(IslandV1.events.window_changed, null, changed => ({ changed }))` |
| 查询 | `cx.run(async move { island.windows(Caller::default(), ()).await }, Act::Listed);` | `cx.run(island.windows(), listed => ({ listed }), e => ({ error: String(e) }))` |
| 退订 | 保存 `watch`，停用时 `cx.unwatch(watch)` | 订阅后 `cx.onDispose(off)` |

要修改窗口，把上面异步块里的开窗代码换成更新请求。只传要改的字段。

- Rust 每次先写 `let mut change = UpdateWindow { id: "doc#two".into(), ..Default::default() };`。按下表赋值，最后返回 `island.update_window(Caller::default(), change).await`。
- Node 在异步函数里写 `const id = 'doc#two'`。例如隐藏时写 `await island.update_window({ id, visible: false })`。

| 操作 | Rust 赋值 | Node 请求 |
|---|---|---|
| 移动和缩放 | `change.bounds = Some(WindowBounds { x: 100, y: 80, width: 500, height: 320 });` | `{ id, bounds: { x: 100, y: 80, width: 500, height: 320 } }` |
| 隐藏 | `change.visible = Some(false);` | `{ id, visible: false }` |
| 开启点穿 | `change.click_through = Some(true);` | `{ id, click_through: true }` |
| 显示并恢复点击 | `change.visible = Some(true); change.click_through = Some(false);` | `{ id, visible: true, click_through: false }` |

关一份用 `window` 填完整编号。Rust 写 `island.close_window(Caller::default(), CloseWindow::new("doc#two".into())).await`，Node 写 `await island.close_window({ window: 'doc#two' })`。默认的 `doc` 仍开着。只收起岛用 `close`。

完整的按钮、错误处理和查询见 [window-control](examples/window-control/) 的 [Rust 入口](examples/window-control/src/lib.rs) 和 [Node 入口](examples/window-control/src/index.ts)。Rust 的 `FakeIsland` 可以用 `windows_asked()` 和 `closed()` 看请求。界面可用 `fake.show(&Surface::new(Point::Window, "doc#two"))`。

#### 后台开不抢焦点的小窗

闹钟响铃、跟着前台软件出现的浮窗、划词条这类窗，不用等用户点。在定时器或订阅的回调里照样调 `open_window`，浮屿发现这次调用不带用户操作，就只开窗、不抢键盘焦点。写法和上面一样，没有另外的方法或参数。用户点进窗里以后，它才接管键盘。

```toml
uses = ["island/v1", "timer/v1"]
points = [
  { kind = "plugin-window/v1", id = "ring", title = { zh = "响铃", en = "Ringing" }, window = "small", width = 320, height = 200 },
]
```

- 只能开 `popup` 和不贴边的 `small`。普通窗口、侧预览、任务栏小条和贴边小窗报 `unsupported`。
- 要一直留到用户处理的用 `small`。`popup` 在用户切到别的窗口时自己收起，适合划词条。要过几秒自动消失，自己定时调 `close_window`。
- 每个插件同时最多一扇这样的窗，隐藏的也算，要换一扇先关掉。60 秒内最多开 12 次。超过都报 `busy`。
- 勿扰、静音的应用场景、全屏程序挡住岛，或用户关掉了这个插件的打断开关时，报 `busy`，不排队补开。这些只在开窗时判断，已经开着的窗不会因此收起。需要别漏掉的事，同时发一条通知或记在岛页里。
- 目标窗口已经开着时直接成功，位置和焦点都不动。用 `update_window` 隐藏过的窗报 `unsupported`，关掉再开。
- Windows 和 macOS 同一套规则。macOS 上的焦点行为还没有真机核对。
- 假主程序默认不加限制。测试里先调 `FakeIsland::limit_background()` 看同时一扇，`hush(true)` 模拟勿扰；种类和次数限制它不检查。

#### 用自己的网页画窗口

一扇普通窗口直接显示包里的 HTML，React、Vue、编辑器库都能用。代价是内存：普通页面开着时，Mac 约多占 52 MB，Windows 约 165 MB，关掉就还回去。组件画得出来的先用组件。Fuyu Next 0.1.4 起支持。

##### 写清单

```toml
points = [
  { kind = "plugin-window/v1", id = "page", title = { zh = "便签板", en = "Notes" }, page = "assets/page/index.html", page_by_choice = true },
]
```

| 键 | 写什么 |
|---|---|
| `page` | `assets/<文件夹>/<名字>.html`。页面只读得到这个文件夹里的文件 |
| `page_by_choice` | 写 `true` 就带两套界面：默认画你的 `view`，用户在插件设置里打开「用网页界面」才换。不写就只有网页 |
| `min_fuyu` | 写 `"0.1.4"`。更早的版本不认识 `page`，会照旧画你的 `view` |

再用 `open_window` 在用户操作里打开。后台打开报 `unsupported`。

##### 页面里能用的

页面里有一个 `window.fuyu`：

| 写法 | 作用 |
|---|---|
| `fuyu.send(值)` | 发给插件，能转成 JSON 就行，一条不超过 256 KB |
| `fuyu.on(值 => {})` | 收插件发来的，返回退订函数。订阅之前到的先攒着，最多 64 条 |
| `fuyu.onLook(外观 => {})`、`fuyu.look` | 深浅、对比度、语言、颜色、字体，换了会再叫 |

颜色用 CSS 变量，换配色时自动跟着变：`--fuyu-base`、`--fuyu-card`、`--fuyu-text`、`--fuyu-dim`、`--fuyu-accent`，字体是 `--fuyu-font`。`<html>` 上还有 `data-look="dark"` 或 `"light"`。

##### 插件这边

在 `start` 里收，用 `send_to_page` 回。`window` 是收到的那条里的编号。两套界面共用插件里的同一份数据。

```rust
use fuyu_contracts_island::{IslandV1, PageMessage};
use fuyu_plugin::api::Caller;

cx.watch(IslandV1::page_message(), (), Act::Page);

let island = cx.service::<IslandV1>();
cx.send(async move {
    island.send_to_page(Caller::default(), PageMessage::new(said.window, data)).await
});
```

测试里用 `FakeIsland::sent_to_pages()` 看发了什么。Node 写法和完整例子见 [web-page](node/examples/web-page/README.md)。

- 页面发来的消息不算用户操作。开窗、抢焦点这类事，放在组件的按钮上。
- 换两套界面时插件不会收到通知。没换成网页时 `send_to_page` 报 `unsupported`。

##### 键盘和读屏

- 窗口到最前时键盘自动交给页面。要直接能打字，就给输入框写 `autofocus`。
- Esc 和 Cmd / Ctrl+W 关窗，输入法正在组字时 Esc 只取消组字。页面自己要用 Esc，就在处理时调 `event.preventDefault()`。
- 按钮、输入框用真的 `<button>`、`<input>`，写好名字，读屏才念得出来。

##### 限制

| 项 | 限制 |
|---|---|
| 放在哪 | 只有普通窗口。不能同时写 `hide_from_capture` 和 `click_through` |
| 几扇 | 一个插件 1 扇，所有插件合起来 3 扇，满了报 `busy` |
| 联网 | 外网的请求、图片、脚本都会被拦，也不能用 `eval`。要联网让插件去取，库打包进文件夹 |
| 设备 | 摄像头、麦克风、定位和下载一律拒绝。外部链接交给系统浏览器 |
| 存数据 | 关掉、隐藏窗口或停用插件，页面立刻销毁，`localStorage` 也不留 |
| 文件 | 单个不超过 64 MB，支持中文等 UTF-8 文件名，不要含 `?`、`#`、`%`、`:`、`\` |

写错 `FUYU plugin check` 会报。Windows 上缺 WebView2 时，窗口里会说明并给微软的下载按钮，不用自己处理。

A normal window can show an HTML page from your package. Set `page` on the point (add `page_by_choice` to keep your `view` as the default and let the user switch), talk with `fuyu.send` and `fuyu.on`, and use the `--fuyu-*` variables for colors. The page has no network, camera, microphone, location or downloads, and it is destroyed when the window closes, so keep data in the plugin.

#### 用原生页面画窗口

要自己的布局和交互，又不想为一个浏览器付内存，就用原生页面：用 TSX 写，由 [NSH](https://nsh.dev) 换成系统控件画。普通的列表页开着时，Mac 约多占 27 MB，Windows 约 69 MB，是网页窗口的一半左右。**用得上现成网页库就选网页，其余选原生页面。**

**还在试用**：只有官方插件和用开发者模式加载的插件能用，且目前只支持 Windows x64 和 Apple 芯片 Mac；从市场或本地 `.fuyu` 文件装的第三方插件，以及其他系统，都会退回画 `view`，所以窗口的 `view` 也要写好。Fuyu Next 0.1.5 起支持：在「设置 → 更多 → 开发者」打开「开发者模式」，再用 `FUYU plugin dev` 加载插件就能看到。用户第一次打开页面时，浮屿会下载一个小程序，Mac 约 8 MB，Windows 约 13 MB，只下这一次；带 `page_by_choice = true` 的窗口在离线下载失败、取消或打开失败时，用户可在窗口里直接点「改用普通界面」切回 `view`。

##### 准备

装 NSH 的命令行，版本要用 0.12.0，装了更新的会报「太新」。

macOS：

```bash
curl -fsSL https://nsh.dev/install.sh | NSH_VERSION=v0.12.0 sh
```

Windows（PowerShell）：

```powershell
$env:NSH_VERSION='v0.12.0'; irm https://nsh.dev/install.ps1 | iex
```

装在别处，就把程序的路径写进环境变量 `FUYU_NSH`。

##### 写清单

```toml
points = [
  { kind = "plugin-window/v1", id = "board", title = { zh = "便签板", en = "Notes" }, native_page = "page/main.tsx", page_by_choice = true },
]
```

| 键 | 写什么 |
|---|---|
| `native_page` | TSX 源码的路径，单独放一个文件夹。不能和 `page` 一起写 |
| `page_by_choice` | 写 `true` 就带两套界面：默认画你的 `view`，用户在插件设置里打开「用原生页面」才换 |
| `min_fuyu` | 写 `"0.1.5"`。更早的版本不认识 `native_page`，会照旧画你的 `view` |

##### 写页面

`page/main.tsx`：

```tsx
import { mount, signal, Text, View } from 'nsh'
import { Input } from 'nsh/base'
import { fuyu } from './fuyu'

const notes = signal<string[]>([])
const draft = signal('')

function add() {
  fuyu.send({ add: draft() })
  draft.set('')
}

mount(() => (
  <View class="bg-background" style={{ flex: 1, padding: 20, gap: 12 }}>
    <Input
      autoFocus
      accessibilityLabel="写一张便签"
      class="bg-card text-foreground"
      value={draft()}
      onChange={({ value }) => draft.set(value)}
      onSubmit={add}
      submitBehavior="submit"
    />
    <Each of={notes()}>{note => <Text class="text-foreground">{note()}</Text>}</Each>
  </View>
))

fuyu.on<{ notes: string[] }>(said => notes.set(said.notes))
fuyu.send({ hello: true })
```

- 先跑一次 `FUYU plugin check`：它补上 `page/` 里缺的 `fuyu.ts`、`nsh.json`、`tsconfig.json`，编辑器从这时起认得类型，再检查类型、试编一遍。检查类型要用 TypeScript，第一次会自己下一份，约 10 MB。
- `FUYU plugin build` 把页面编进包里，清单里的路径自动换掉。`FUYU plugin dev` 会盯着 `page/`。
- `page/fuyu.ts` 打包时会换成最新的，不要改。`.nsh/` 是 NSH 自己生成的，别提交。

##### 页面里能用的

| 写法 | 作用 |
|---|---|
| `fuyu.send(值)` | 发给插件，能转成 JSON 就行，一条不超过 256 KB，超了不发 |
| `fuyu.on(值 => {})` | 收插件发来的，返回退订函数。订阅之前到的先攒着，最多 256 条 |
| `fuyu.look`、`fuyu.onLook(外观 => {})` | 深浅、对比度、语言、颜色、字体。`look` 会变，要在界面里直接读 |
| `fuyu.close()` | 关掉这扇窗口 |

插件那头和网页窗口一模一样：`page_message` 收，`send_to_page` 回，见[用自己的网页画窗口](#用自己的网页画窗口)。页面脚本按普通 JSON 解析数字，超过 `2^53 - 1` 的整数请转成十进制字符串再发。

- 第一次打开要先下载小程序时，`open_window` 在下载进度窗显示出来后就回成功，不等下载完。页面能收消息之前，`send_to_page` 报 `not-ready`（下载中、用户取消、没下载成都是它）；页面启动失败或意外关闭，两个调用都报 `failed`；版本不合或当前画的是普通界面，`send_to_page` 报 `unsupported`。窗口还开着时再调一次 `open_window`，会重新下载或重新打开页面。等页面自己发来第一条 `page_message` 再回话最稳。

##### 颜色、图片和输入

- **颜色**用类名，换配色时自动跟着变：`bg-background`、`bg-card`、`bg-primary`、`bg-secondary`、`text-foreground`、`text-muted-foreground`、`text-primary-foreground`、`border-border`。写错的类名 `check` 会提醒。
- **图片**放在 `page/` 里 `import` 进来，用 `<Image src={图} />`。单色图标要写 `tintColor`，不写就是黑的，深色下看不见。
- **输入框**按回车默认会失去焦点，要接着打就写 `submitBehavior="submit"`。
- **读屏**的名字写 `accessibilityLabel`，图片、输入框和只有图标的按钮都要写。

##### 限制

| 项 | 限制 |
|---|---|
| 放在哪 | 只有普通窗口。不能写 `hide_from_capture`、`click_through`、`topmost` |
| 几扇 | 和网页窗口合着算：一个插件 1 扇，所有插件合起来 3 扇 |
| 能用的模块 | 只有 `nsh` 和 `nsh/base`。富文本和代码编辑器、终端、图表用不了 |
| 系统能力 | 不能联网、读写文件、打开链接，要用就让插件去做，再发给页面 |
| 大小 | 脚本最多 2 MiB，内存 64 MB，一次算超过 2 秒会被停掉 |
| 存数据 | 关掉、隐藏窗口页面就销毁，要留的东西发给插件存 |

##### 版本对不上时

NSH 保证旧页面在新版上照常跑，所以浮屿升级后一般不用重新打包。页面比浮屿新，或者旧到不再支持时，带两套界面的退回你的 `view`，只有原生页面的会在窗口里写明该更新谁。

完整例子见 [native-page](node/examples/native-page/README.md)。

A normal window can show a page written in TSX and drawn with system controls by [NSH](https://nsh.dev), at about half the memory of a web page. Install the `nsh` command, version 0.12.0, point `native_page` at the source, and `FUYU plugin build` checks and packages it. Talk with `fuyu.send` and `fuyu.on` from the generated `page/fuyu.ts`, and use classes such as `bg-card` for colors. Fuyu Next has it from 0.1.5, on trial: only official plugins and ones loaded in developer mode get it, others draw their `view`.

#### 不让截屏、录屏和投屏拍到

放密码、验证码的窗口或桌面卡，在接入点上加 `hide_from_capture`。它只对 `plugin-window/v1` 和 `widget/v2` 有效，不写就是不隐藏。

```toml
points = [
  { kind = "plugin-window/v1", id = "code", title = { zh = "验证码", en = "Code" }, window = "popup", hide_from_capture = true },
  { kind = "widget/v2", id = "codes", title = { zh = "验证码", en = "Codes" }, hide_from_capture = true },
]
```

已经开着的窗也能改。Rust 写 `UpdateWindow { id: "code".into(), hide_from_capture: Some(true), ..Default::default() }`，Node 写 `await island.update_window({ id: 'code', hide_from_capture: true })`。不需要用户操作。运行时改的值在窗口关掉后作废，下次打开回到清单的值；弹窗点别处就关了，这类窗写在清单里。`WindowInfo.hide_from_capture` 为真表示已经向系统要到了隐藏。

系统做不到或设置失败时不会装作生效：

- 清单写了这个键的窗口打不开，开窗报 `unsupported`。
- `update_window` 报 `unsupported`，这次请求里别的改动也不做。
- 清单写了这个键的桌面卡不画你的内容，卡上写「无法对录屏隐藏」，`list_widgets` 里这张卡的 `hide_from_capture_failed` 为真。系统根本做不到时 `add_widget` 直接报 `unsupported`。

平台：

- Windows 10 2004 起，软件截图、录屏和会议里的屏幕共享看不到这扇窗（按系统文档，没有真机核对）。更早的版本按系统说明只会拍成黑块，没验证。
- macOS 14 及以前有效，没有真机核对。macOS 15 起系统的录屏接口不理会这个设置，也没有别的公开办法，所以一律当作做不到。
- 想在做不到的系统上也能开窗，清单就别写键：开窗后先画遮住的内容，`update_window` 成功了再画真内容。

它挡不住这些，敏感内容别只靠它：

- 拿手机、相机对着屏幕拍。
- 采集卡和硬件录屏。把画面镜像或扩展到电视、投影仪（含无线投屏、隔空播放）时，对方是当显示器用的，别指望看不见。
- 远程桌面和远程控制软件（没验证）；浮屿跑在虚拟机里时，宿主机的截图。
- 能读无障碍信息的程序，它可以直接读到文字；有管理员权限的恶意软件。
- 同样的内容放在别处：岛上的页、首页组件、收起条、横幅、通知、剪贴板、设置页都照样能拍到。只管带键的那一扇窗、那张桌面卡。
- 窗口标题可能出现在别的程序的窗口列表里，标题别放敏感内容。
- 反过来，用户自己截图、长截图也拍不到它。

测试里调 `FakeIsland::cannot_hide_from_capture()`，之后要求隐藏的 `update_window` 报 `unsupported`；假主程序不读清单里的键。

`hide_from_capture` keeps a plugin window or desktop card out of software screenshots, recordings and screen sharing on Windows and macOS 14 or earlier. Where the system cannot do it, the call is `unsupported` or the card withholds your content. It does not stop cameras, capture cards or mirrored displays.

#### 什么时候算生效

- 抢焦点的开窗、传 `visible: true` 或 `click_through: true` 要由用户操作触发。主程序判断来源，后台请求可能得到 `unsupported`；后台开窗见上一节。开启点穿前，在岛页留一个恢复按钮。也可以按住 Shift 或再次唤起这扇窗恢复点击。
- 接入窗口管理器时，开窗和恢复隐藏窗口会等到显示才回成功。更新成功只说明请求已处理，位置还可能变化。看 `window_changed` 里最新的 `WindowInfo.bounds`，刚移动就查可能还是旧值。只想移动时，先取最近的宽高，传完整的 `bounds`。
- `windows` 只列自己的实例，包含隐藏的。`visible` 回调告诉你界面是否可见。事件里 `visible = false` 不一定关了，`closed = true` 才能从列表删掉。隐藏仍占名额，关闭才释放。当前每个插件最多 8 扇，全局最多 24 扇，满了会报 `busy`。
- 取消等待不会撤销已执行的操作。Rust 丢弃等待中的调用会发出取消请求。Node 可在第二个参数传 `{ signal }`，重查时别复用已取消的信号。遇到 `cancelled`、超时或漏事件（Rust 的 `events_missed`、Node 的 `eventsMissed`），重新调 `windows`，按完整编号核对后再决定要不要重试。
- 岛启动失败进入救援模式时，没有窗口管理器。默认实例仍可走旧开关窗入口，成功只说明请求已发出，窗口可能根本没显示。具名开窗、修改、查询和订阅会报 `unsupported`。订阅失败看 Rust 的 `watch_failed` 或 Node 的 `cx.watch` 第四个参数。保留不依赖窗口的命令，别反复开窗。

#### 窗口种类和平台

- 省略 `window` 或写 `"normal"` 是普通窗口，默认 760 × 540，可缩放，默认不置顶。`"popup"` 是弹窗，点别处就收，能用图钉固定。`"small"` 是小窗，持续打开，在前台再按快捷键可关。弹窗和小窗默认置顶，清单宽高各 240 到 900，默认 380 × 559。
- `at = "pointer"` 在鼠标旁，`"center"` 在屏幕中间。弹窗默认在鼠标旁，小窗默认先居中，以后记住位置。用 `at_setting = "place"` 让用户通过设置选。侧预览 `"side"` 用 `beside` 指向已显示的主窗，位置跟随主窗。贴边小窗用 `edge`，打开省略 `at`，更新省略 `bounds`，见 [edge-bar](examples/edge-bar/)。
- `x`、`y` 是窗口左上角相对主屏左上角的桌面坐标。Windows 用物理像素，左边或上方的副屏可以为负。Mac 用点。两边的 `width`、`height` 都是逻辑尺寸，不要再乘缩放倍数。
- Windows 横向任务栏用 `window = "taskbar"`。同一块屏的同一个位置互斥，不同屏幕互不冲突。清单可用 `screen`（`"primary"`、`"all"` 或 Windows `screen/v1` 显示器 id，默认 `"primary"`）和 `screen_setting` 选屏，用 `auto_open = true` 在启动时自动出现（用户手动关掉过的不再自己回来，直到再次手动打开）。`all` 里拔掉的屏幕收起，插回来再出现；单独指定的屏幕断开时暂用主屏，不改设置，接回再回去。位置被占或用户选了别的插件时会报 `busy`。不能传 `instance` 或 `at`。改尺寸只改宽度（40 到 480），保留原位置和高度，别传置顶或点穿。隐藏仍占位，见 [taskbar-screen](examples/taskbar-screen/)。
- Mac 开任务栏小条会报 `unsupported`。要在 Mac 菜单栏放独立项目，见下方的弹窗例子。
- 只想用快捷键开默认窗口时，命令写 `view = "doc"`。快捷键直接处理窗口，跳过 `command`。要在回调里开两份，就别让这条命令的 `view` 指向窗口。让用户在窗口和岛页之间选，用 `opens_island = true` 和 `view_setting = "<设置键>"`。Windows 还可用 `win_v_setting = "<开关的键>"` 让开关打开时用 Win+V 触发。

#### 点 Mac 菜单栏项目打开弹窗

把下面的接入点和命令加到现有清单。已有 `points` 或 `commands` 数组时，把条目并进去。命令的 `view` 和 `mac_menu_anchor` 都填同一个默认弹窗的 id。Rust 示例开 `counter`，Node 示例开 `note`。用 `view` 回调画窗口，窗内按钮交给 `act`。这次点击不用自己调 `open_window`。

**Rust 插件**写在 [Cargo.toml](examples/menu-item/rust/Cargo.toml#L24-L44)。

```toml
[package.metadata.fuyu]
points = [{ kind = "plugin-window/v1", id = "counter", window = "popup", title = { zh = "计数", en = "Count" } }]

[[package.metadata.fuyu.commands]]
id = "open"
title = { zh = "打开计数器", en = "Open counter" }
view = "counter"
mac_menu_anchor = "counter"

[package.metadata.fuyu.commands.mac_menu_item]
title = { zh = "计数", en = "Count" }
tooltip = { zh = "查看次数", en = "Show count" }
icon = "hash"
```

**Node 插件**写在 [package.json](examples/menu-item/node/package.json#L20-L37)。

```json
{
  "fuyu": {
    "runtime": "node",
    "points": [{
      "kind": "plugin-window/v1", "id": "note", "window": "popup",
      "title": { "zh": "便签", "en": "Note" }
    }],
    "commands": [{
      "id": "open", "title": { "zh": "打开便签", "en": "Open note" },
      "view": "note", "mac_menu_anchor": "note",
      "mac_menu_item": {
        "title": { "zh": "便签", "en": "Note" },
        "tooltip": { "zh": "查看提醒", "en": "Show reminder" },
        "icon": "hash"
      }
    }]
  }
}
```

**菜单项没出现时**，先跑 `FUYU plugin check <文件夹>`。报错里有命令名和字段路径。菜单栏的回退提醒写到标准错误，不会让检查失败。用 `FUYU plugin docs plugin-window/v1` 或 `FUYU plugin docs island/v1` 查例子。

插件要支持 Mac。每个插件按命令顺序只显示第一条有效的 `mac_menu_item`。它只收下面三项。

| 字段 | 写法 |
|---|---|
| `title` | 必填。把 `zh` 和 `en` 放进 `title`。每种语言 1 到 12 个字符，首尾空格也计数。不能全空白或含控制字符。 |
| `tooltip` | 可省，默认用命令标题。写了就要中英两个字符串。去掉首尾空白后，空串或含控制字符就用短标题。最多显示 120 个字符。 |
| `icon` | 可省。填内置名，如 `hash`。这里不读插件图片。找不到时只显示文字。 |

**弹窗没出现在项目下方时**，按下面几步看。

1. 在同一项上左键按下、松开。右键和 Control 点击不触发。停用或换包前的旧点击会丢弃。快捷键、托盘和插件自己开的窗都不带这次坐标。
2. `mac_menu_anchor` 可省。写时用本插件所有接入点中唯一的 `popup` id 字符串，不填 `true` 或 `note#two`。`view_setting` 选到已有接入点时优先，否则用 `view`。没写锚点或当前目标不匹配时走普通命令。选中窗口就直接开关窗口，跳过 `command`。没选中窗口才调 `command`。
3. 目标只要写了 `at`、`at_setting`、`x`、`y` 或 `edge` 中任何一项，就不用菜单栏定位。固定坐标要成对写 `x`、`y`。`edge` 只给贴边小窗用。用户钉住的位置优先。
4. 只定位新建的默认实例。浮屿按松开时的项目矩形选屏。点副屏上的项目，弹窗也在副屏。靠边时向内挪，空间不足时缩小。拿不到有效矩形或找不到对应屏幕时，普通弹窗按鼠标定位。已有窗口和隐藏后恢复的窗口不重新对齐。再点通常收起，点穿时先恢复点击。
5. 菜单栏点击没有开窗回执。目标失效时可能直接忽略，其他拒绝走宿主的日志和退回流程。别依赖插件收到失败通知。需要结果时，从用户操作里调用上面的窗口服务，按[什么时候算生效](#什么时候算生效)核对。

Windows 忽略 `mac_menu_item` 和 `mac_menu_anchor`，可以照常用普通命令。`in_tray` 单独控制托盘菜单。菜单栏点击不需要绑定快捷键。要给命令加默认快捷键用 `key`，Mac 优先用 `mac_key`。用户自己设的键优先。

### 查插件命令和主程序备份

别的插件有哪些命令，问 `commands/v1`（包 `fuyu-contracts-plugins`）：`list(())` 是所有开着的插件的命令，`plugins(())` 是装着的插件，`run(Run { plugin, id })` 等于按了它的快捷键，变了来 `changed`。测试用 `FakeCommands`。

主程序给全部数据做的备份，问 `backup/v1`（同一个包）：`list(())` 新的在前，`make(())` 现在做一份，`restore(Restore { name })` 换回某一份。`restore` 只在用户刚点了什么的时候能用，主程序会自己弹框再问一遍，点了“是”就关掉重开、换回数据，返回值说用户点没点“是”。磁盘满了是 `no-room`，备份坏了是 `damaged`，没有这一份是 `not-found`，前一件还没做完是 `busy`。测试用 `FakeBackups`。

### 只在某些程序里生效

要让一条命令出现在托盘菜单里，加 `in_tray = true`。托盘里插件命令最多 8 条，多出来的不显示。

`only_in` 写程序名或文件名（`Code`、`code.exe`、`Safari.app`），比较时忽略大小写和 `.exe`、`.app` 后缀。空着就是哪里都生效。别的程序在前台时按这个键什么都不发生；键仍然被浮屿占着。

### 拿选中的文字

`takes_selection = true` 的命令，按快捷键时浮屿先取前台程序里选中的文字，再调 `command`，用 `cx.value::<Selection>()` 读。要加依赖 `fuyu-system-input = { path = "<sdk>/system/input" }`。

| 取到什么 | 收到的值 | JSON |
|---|---|---|
| 文字 | `Selection::Text { text, cut }`，超过 10 万字只给前面并置 `cut` | `{"got":"text","text":…,"cut":false}` |
| 没有选中，或是密码框、密码管理器 | `Selection::Nothing` | `{"got":"nothing"}` |
| 前台是以管理员身份运行的窗口 | `Selection::Elevated` | `{"got":"elevated"}` |
| 剪贴板存不下来，所以没去复制 | `Selection::Unsaved` | `{"got":"unsaved"}` |

上一次还没取完时再按，这次什么都不发生。

### 在插件间递东西

接收方给命令加 `accepts = ["text", "files", "image", "url"]`，只写自己能接的种类。没写就不接投递。给搜索没找到结果时用的命令加 `fallback = true`，每个插件最多两条。`commands/v1` 的 `fallback(())` 只列出这些兜底命令。能接什么用下面的 `find` 查。原来的快捷键、选中文字、外部文件和深链输入格式都照旧。

发送方在 `uses` 写 `intents/v1`，用 `fuyu_contracts_plugins::intents` 的 `IntentsV1`。先查，选好再发。下面在异步任务里发送用户选好的那一项。`target` 要原样取自这次查询，不能自己拼。

```rust
let targets = intents.find(Caller::default(), Find { kind: Kind::Files, count: 2 }).await?;
if let Some(target) = targets.get(selected_index).cloned() {
    let payload = Payload::Files(vec![first, second]);
    let receipt = intents.dispatch(Caller::default(), Dispatch { target, payload }).await?;
    eprintln!("交给了 {} 的 {}", receipt.plugin, receipt.command);
}
```

- `files` 按原顺序传 1 到 256 条路径，其他种类的 `count` 固定是 1。查不到目标就隐藏按钮。用户取消就不调 `dispatch`。
- 每次查询的所有候选共用一张票。每个发送者只保留最近 32 组非空候选。选过、目标停用或票过期后不能再投。只确认交到了哪个命令。超时或收到 `peer-gone` 时别自动重发。
- 接收方在 `command` 里读 `cx.value::<Payload>()`。图片只传自己的 blob 编号。用 `cx.run` 在这次命令里读完。命令结束、超时或取消就收回借用。接收方不释放原图。
- Node 插件从 `@fuyu-app/plugin` 引入 `IntentsV1`。用 `cx.service(IntentsV1).find({ kind: 'files', count: paths.length })` 和 `dispatch({ target, payload: { files: paths } })`。接收方的 `cx.value` 只有一个键，分别为 `text`、`files`、`image` 或 `url`。图片编号是 `bigint`。

### 改好文字再拿回来

划词或剪贴板面板要“改写后填回去”时用这一套。改写方单独写一条命令，清单里加 `answers = true` 和 `accepts`。`max_chars = 4000` 表示超过这么多字就不列出来（按文字或链接的字数算）。这种命令不要配快捷键：别处按到时结果没人要，还最多只等 10 秒。

```toml
commands = [{ id = "tidy", title = { zh = "整理 JSON", en = "Tidy JSON" }, accepts = ["text"], answers = true }]
```

接收方在 `command` 里叫一次 `cx.answer`，可以等异步的事做完再给：

```rust
fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
    if command == "tidy" && let Some(Payload::Text(text)) = cx.value::<Payload>() {
        cx.answer(async move { tidy(&text).ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "不是 JSON")) });
    }
}
```

发起方用 `answering` 按选中的内容列按钮（列不出就隐藏），点了再 `call`：

```rust
let payload = Payload::Text(selected);
let targets = intents.answering(Caller::default(), payload.clone()).await?;
if let Some(target) = targets.first().cloned() {
    let done = intents.call(Caller::default(), Dispatch { target, payload }).await?;
    eprintln!("{}", done.text);
}
```

- `find` 和 `dispatch` 不列、不接这种命令；`call` 也只接 `answering` 给的那一项。选择只能用一次，规矩同上。
- 最多等 120 秒，超时回 `timeout`，对方会收到取消。对方停用、换包、崩了回失败（`peer-gone` 等）。对方没叫 `cx.answer` 回 `unsupported`。发起方插件停掉时这次调用一起取消。
- 每次调用的结果只回到发起它的那一次。同一个插件连着发几次时，在动作里带上自己的序号，旧序号的结果丢掉。
- 文字只回给发起方，浮屿不替你粘贴。图片投递时要在给出结果前读完。
- 测试：发起方用 `FakeIntents::set_answering`，接收方用 `Fake::command_answer`。Windows 和 Mac 一样。

### 接链接和文件

命令可以声明自己接 `fuyu://` 链接或双击打开的文件，不需要设快捷键，通常同时写 `opens_island = true` 和 `view`：

```toml
commands = [
  { id = "import", title = { zh = "导入", en = "Import" }, opens_island = true, view = "main", opens_links = ["action/import"], opens_files = [".fuyuaction", ".fuyu-action.json"] },
]
```

- `opens_links` 写 `fuyu://` 后面、`?` 前面那一段，整段对上才算，不分大小写，末尾的 `/` 和 `#` 后面的部分忽略；不能写空的，也不能带 `?`、`#` 或空白。
- `opens_files` 写文件名的后缀，必须以 `.` 开头，不分大小写；插件包后缀（`.fuyu` 等）归浮屿自己，写了也不会交给插件。
- 同一段深链由先装的处理。多个命令都能打开同一文件时，主程序列出前六个供用户选。关掉就取消。选中的命令不在了，不会自动换一家。每个插件的 `opens_files` 合计最多八项。
- 主程序自己读外部文件，只收不超过 64 KB 的 UTF-8 普通文件，只交文件名（不带路径）和正文。
- 网页和别人发来的文件都不可信：**只打开预览页给用户看，绝不能不经界面确认就自动执行、导入或安装。**

收到的值是 `fuyu-contracts-island` 里的 `Handed`，用 `cx.value::<Handed>()` 读：

| 来源 | 收到的值 | JSON |
|---|---|---|
| `fuyu://` 链接 | `Handed::Link { link }` | `{"handed":"link","link":…}` |
| 文件 | `Handed::File { name, text }` | `{"handed":"file","name":…,"text":…}` |

```rust
use fuyu_contracts_island::Handed;

fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
    if command == "import" {
        match cx.value::<Handed>() {
            Some(Handed::Link { link }) => self.show_preview(link),
            Some(Handed::File { text, .. }) => self.show_preview(text),
            None => {}
        }
    }
}
```

测试里用 `fake.command_with("import", &Handed::Link { link: "fuyu://action/import?d=…".into() })` 调它。

## 7. 保存数据和设置

### 状态

见第 3 节：放进结构体字段就行。

### 数据文件

`std::fs` 里写**相对路径**，读写的就是插件自己的数据目录：`std::fs::write("notes.txt", text)`。测试跑在普通电脑上，相对路径会落在插件源码文件夹里，所以把读写和计算分开，测试只测计算。

系统服务给你的完整路径要用 `std::fs` 打开时，先过一遍 `fuyu_plugin::file_path(&path)`。

### 大文件和字节

`fuyu_system_base::pieces::read_utf8` 按段读文件。第一个参数是文件总字节上限。下例的 `fs` 是 `&dyn Fs`，`path` 是 `&str`。文件超过上限返回 `too-large`。中途变长、变短或 UTF-8 不完整时返回错误。

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::read_utf8;
use fuyu_system_data::fs::{Fs, Read};

async fn load(fs: &dyn Fs, path: &str) -> Result<String, fuyu_plugin::Failure> {
    read_utf8(8 << 20, |offset, length| async move {
        let request = Read::new(path.to_owned()).with_offset(offset).with_length(Some(length)).with_blob(false);
        let part = fs.read(Caller::default(), request).await?;
        Ok((part.content, part.size))
    }).await
}
```

边读边处理用 `pieces::each_utf8(limit, read, take)`。每次给 `take` 一段完整的 UTF-8。返回错误就停止。

- 裸 Base64 和剪贴板图片的 `inline` 字段用 `Bytes::from_base64` 和 `bytes.base64()`。剪贴板文字的 `inline` 是原文。SQLite 的字节值用 `Bytes::try_from(value)` 和 `db::Value::from(bytes)`。
- `Content::read_bytes(content, blob, limit)` 统一读文本、字节和 blob。知道编号也能用 `blob::read_bytes(blob, id, limit)`。借来的不用释放。
- 同时拿到两份自己的数据时，用 `blob::with_owned(blob, [id1, id2], async { ... }).await`。内部返回错误也会逐个释放。要让外层任务跑完，直接丢弃任务无法等待释放。Node 用 `cx.blobs.withOwned([id1, id2], async () => ...)` 和 `cx.blobs.read(source)`，内联字节用 `Uint8Array`。
- 剪贴板历史的小记录用 `get`。长内容用 `get_part(Caller::default(), ReadPart::new(id).with_html(html).with_offset(offset))`。文字和 HTML 分开读，每次最多 512 KiB。第一次传 0，然后原样传回 `next`。没有 `next` 就读完了。没有 `value` 表示内容不存在或不对外提供。分次读取期间记录可能被改写。
- Node 调 SQLite 时整数用 `bigint`，浮点数用 `number`。线上整数保留十进制原文，浮点数带标记，例如 `{"f":"1e0"}`。旧的 JSON 小数仍能读。自写桥接时用 SDK 的 `parseWire` 和 `stringifyWire`。

### 改别的程序的配置

往别人的配置文件里写东西（AI 工具的钩子、MCP 服务），不要用 `std::fs`，用 `fs/v1` 的 `edit`，写的时候把怎么撤一起交上：

```rust
let content = fuyu_libs_edits::json::add(&now, &["hooks", "Stop"], &entry)?;
fs.edit(caller, Edit {
    path,
    content,
    undo: vec![Step::CutItems { under: vec!["hooks".into()], words: program.clone() }],
    lasts: Lasts::UntilOff,
}).await?;
```

- 用户停用、卸载你的插件时，浮屿照着撤，**不用你在跑**。再打开时要不要重新写，由你自己决定，所以记住「用户要过」这件事。
- 撤的五种写法：`CutBlock` 删掉两行标记之间的，`CutItems` 删掉列表里提到某个词的那几项，`PutKey` 把一个键改回原来的值，`PutItem` 把换掉的那一项放回去，`PutText` 把换掉的那段文字接回末尾（TOML 这类纯文本用，文件里已经有就不加）。`words` 要写只有你自己才有的，例如程序的完整路径。
- 撤的是那时候的文件，用户中途改的会留下。撤完和原来一样，就一个字节不差地还回去；文件本来没有，就删掉。
- 照你写的撤不干净、文件读不懂、是个链接，`edit` 都直接报错，什么都不写。
- 用户在你的页面上点「移除」时，调 `undo`，不用自己写一遍撤的代码。
- 只改一会儿的用 `Lasts::UntilStopped`：插件一停、浮屿一退就撤。
- 测试里 `FakeFs` 照同样的规则撤，`turned_off("插件")` 就是停用。
- 保住注释和排版的算法在 `fuyu-libs-edits`：`json` 认带注释的 JSON，`block` 管 TOML、YAML 这类用标记行圈起来的一段。

### 设置

写在清单里，浮屿据此画设置页。插件读取用户的选择。迁移旧设置时，`legacy/v1` 的 `adopt_settings` 可以填入用户还没选过的值。

```toml
settings = [
  { key = "goal", kind = "choice", title = { zh = "目标", en = "Goal" }, options = [5, 8, 10], default = 8 },
  { key = "sound", kind = "toggle", title = { zh = "响一声", en = "Play a sound" }, default = true },
  { key = "unit", kind = "choice", title = { zh = "单位", en = "Unit" }, options = [
    { value = "ml", zh = "毫升", en = "ml" },
    { value = "cup", zh = "杯", en = "cups" },
  ], default = "cup" },
]
```

```rust
let goal = env.try_setting::<u32>("goal")?.unwrap_or(8);
let sound = cx.try_setting::<bool>("sound")?.unwrap_or(true);
let unit = env.try_setting::<String>("unit")?.unwrap_or_else(|| "cup".into());
```

上例放在返回 `Result` 的函数里。缺键得到 `Ok(None)`，零和假照原值读。先按原类型读，读不出才试数字和数字字符串互转。其他错值返回 `bad-params`，错误里带键名。旧的 `setting` 仍按类型默认值兜底。

要按清单生成设置键，把 `fuyu-plugin` 也放进 `[build-dependencies]`。在插件的 `build.rs` 写入下面的内容。

```rust
fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    let source = fuyu_plugin::generate_settings(include_str!("Cargo.toml")).expect("settings");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("settings.rs"), source).unwrap();
}
```

在插件的模块里写 `include!(concat!(env!("OUT_DIR"), "/settings.rs"));`。上例会生成 `GOAL`、`SOUND`、`UNIT`。调用 `GOAL.read(env)?` 得到 `i64`。只有缺键时才用清单默认值。没有默认值就报 `not-found`。

- 能改的 `kind`：`toggle`、`number`、`slider`（要写 `min`、`max`）、`choice`、`multi`、`select`、`text`、`multiline`、`list`、`color`、`file`、`folder`、`hotkey`、`time`、`weekday`、`date`。`password` 能填、换和清空。
- `weekday` 存的是数字数组，1 是周一、7 是周日，读成 `Vec<u8>`。
- `settings_groups` 声明组，设置项的 `section` 填组 id。对象列表用 `kind = "list"`、`item_fields` 和指向文本列的 `id_key`。`env.try_setting::<Vec<T>>(键)` 能区分缺键和类型错误。
- `password` 要写唯一的 `secret_id`，不填默认值。用户填的内容存进系统钥匙串，插件用 `secrets/v1` 按 `secret_id` 这个名字读，设置值里没有它；改了不会通知插件，用的时候现读。`options_from` 能声明动态候选。两者在设置窗里都能用。
- 可以写 `help = { zh, en }`、`min`、`max`、`systems = ["windows"]`。
- 还没做好的设置写 `hidden = true`：设置页不显示它，键和存过的值留着，读到的还是存的值或默认值。
- 改了之后调 `settings_changed`；看得见的页自动重画。
- 一项只在另一项是某个值时才有用，就写 `show_if`，用户改了那一项它当场出现或收起：

```toml
settings = [
  { key = "sound", kind = "toggle", title = { zh = "响一声", en = "Play a sound" }, default = true },
  { key = "volume", kind = "slider", min = 0, max = 100, title = { zh = "音量", en = "Volume" }, default = 60, show_if = { key = "sound", is = true } },
]
```

`key` 是同一个插件里的另一项。`is` 可以是数组，对上一个就算；那一项是 `multi`、`list`、`weekday` 时，值里有一个对上就算；不写 `is` 等于 `is = true`。几个条件要同时成立就写成数组 `show_if = [{ … }, { … }]`。那一项自己没显示，这一项也不显示。藏起来的项值还在，插件照样读得到。写错了打包时会报，已经装上的则照样显示。

#### 插件改自己的设置

导入备份、撤销一次改错、在自己画的页面里改选项，都用 `own-settings/v1`。在 `uses` 加 `"own-settings/v1"`，依赖 `fuyu-contracts-plugins`。

下例还要导入 `fuyu_plugin::api::Caller`，给 `Act` 加 `Saved(Result<(), fuyu_plugin::Failure>)`。

```rust
use fuyu_contracts_plugins::own_settings::{OwnSettingsV1, Patch};

let patch = Patch::new()
    .put(cx.settings(), "unit", "cup")
    .reset(cx.settings(), "goal");
let own = cx.service::<OwnSettingsV1>();
cx.run(async move { own.patch(Caller::default(), patch).await }, Act::Saved);
```

- 只能改调用者自己的设置。整批一起写，有一项不对就什么都不写。
- 校验和设置窗口一样。`password` 项和清单里没有的键回 `bad-params`。文件和文件夹项还要过路径检查。密钥仍放 `password` 项，别写进普通设置。
- `put` 和 `reset` 会带上 `cx.settings()` 里这一项的值。和主程序读到的有效值对不上，整批回 `conflict`。
- 正在备份或插件正在更新时回 `not-ready`，读写文件失败回 `io`。
- 开着的设置窗口不一定当场刷新。用户在旧值上接着改会按冲突拒掉，不会盖掉你写的值。
- 测试用 `FakeOwnSettings`：`set_current` 模拟用户刚改过，`patches()` 查写了什么。它不认清单，恢复默认值在假实现里就是删掉。

**收到 `Act::Saved(Ok(()))` 就结束这笔等待，不用再等 `settings_changed`。** `cx.settings()` 只读快照。启动后，每次收到设置消息，开发包先换快照，再调 `settings_changed`。回执本身不更新快照。

按[双 Dock 的清单](examples/dual-dock/rust/Cargo.toml#L34-L55)推演，乙是 `bar#b`。共用的 `screen` 默认是 `"primary"`，乙的 `b_screen` 没有默认值。

1. 给 `b_screen` 写 `"primary"`，乙就跟随系统主屏，哪怕 `screen` 选了副屏。用 `Patch::new().reset(cx.settings(), "b_screen")` 清掉覆盖，乙才跟随 `screen`。
2. 盘上已经没有 `b_screen` 时，用仍是 `"primary"` 的旧快照再清会回 `conflict`。快照里这一项是 `null` 时，再单独清一次，校验通过就回 `Ok(())`，不写盘，也不发设置消息。
3. 清掉显式存成 `"primary"` 的 `screen`，写盘成功后主程序会发设置消息。有效值仍是 `"primary"`，[回调](examples/dual-dock/rust/src/lib.rs#L175-L183)里 `cx.setting_changed("screen")` 为 `false`，不用为它换屏。

同一项建议一次只发一笔。清除期间用户又选了主屏，就把新选择单独留着。

- 设置消息不带请求编号。消息先到就按变化刷新，继续等回执。回执先到就结束本笔，消息晚到也照常刷新。两者都别盖掉新选择，也别在回调里无条件再写。
- 收到 `Err` 也结束本笔，显示原因。遇到 `conflict` 别重发旧请求。核对最新快照和用户选择，确实还要写才重新构造 `Patch`。

设置写成功，窗口还可能没移到位。见[只改第二扇窗](#只改第二扇窗)。看 `bar#b` 的 `window_changed`，漏了就用 `windows` 重查 `bounds`。实际落位要在 Windows 和 Mac 上分别核对。

Node 写法见 [node/GUIDE.md](node/GUIDE.md#插件改自己的设置--change-your-own-settings)。

#### 下拉打字联想

`select`、`choice`、`multi` 项同时写 `options_from` 和 `searchable = true`，用户在下拉里打字停约四分之一秒后，浮屿用同一个 `settings_options` 再问一次，`query.query` 是打的字。

- `query.query` 为空：照常给整份候选。**把现在选中的值也放进去**（`cx.settings()` 能读），不然重开设置窗后它会显示成失效的选择。
- 不为空：只给匹配的项。它们并进现有候选，按拼音、别名匹配到的也会显示。
- 候选的写法和平时一样。整份候选可以是空的，下拉照样能打字。
- 不写 `searchable` 的项收不到带字的查询。

### 自画设置块

只要保存文字、开关等选项，用上面的 `settings` 就够了。要让用户边改文字边试颜色，可以在同一组加一块插件画的内容。在设置窗的插件列表里打开「标签预览」。运行 `fuyu plugin docs settings.page/v2` 或 `fuyu plugin docs settings.page` 可查两种插件的完整例子。

#### 在同一组放文字和预览

把下面的项合进 `Cargo.toml` 已有的 `[package.metadata.fuyu]`，保留其他接入点。对照[完整清单](examples/settings-view/rust/Cargo.toml)、[入口](examples/settings-view/rust/src/lib.rs)和 [Node 写法](node/GUIDE.md#自画设置块)。

```toml
[package.metadata.fuyu]
runtime = "rust"
points = [
  { kind = "settings.page/v2", id = "sample", title = { zh = "预览", en = "Preview" } },
]
settings_groups = [{ id = "labels", title = { zh = "标签", en = "Label" } }]
settings = [
  { key = "caption", kind = "text", section = "labels", title = { zh = "文字", en = "Text" }, default = "Fuyu", max_length = 32 },
]
settings_blocks = [
  { id = "swatch", kind = "preview", section = "labels", order = 1, view_id = "sample", watch = ["caption"], height = 144, fallback = { zh = "预览暂时不可用，上面仍能改文字。", en = "Preview unavailable. You can still edit the text above." } },
]
```

- **只画一块**时，上例只留 `points` 就能声明入口。设置窗自动补一个 `kind = "view"` 的块，`id` 和 `view_id` 都是 `sample`。插件仍要实现 `view`。旧清单没写 `runtime` 也按 Rust 插件读。
- **指定位置**时，保留分组，把上例的 `settings_blocks` 换成 `settings_blocks = [{ id = "swatch", kind = "view", view_id = "sample", section = "labels", order = 1 }]`。`section` 指向组 id。组内普通项和块按 `order` 从小到大排，默认 0。`height` 是 80 到 360 之间的整数逻辑像素，超出的部分在框里滚动。`view` 不写就按内容高，`env.frame().height` 给 160；`preview` 不写是 160。`fallback` 可省，写时中英文都要有字。
- **要看普通表单的草稿**时，按上例用 `preview`。`watch` 默认空，填本插件已有的非密码设置键。`view` 也可以用 `watch` 跟踪变化，但没有下面的文字替换。

普通表单负责校验和保存 `caption`。插件从 `env` 读到已生效的值，收到设置变更时走 `settings_changed`。**草稿不会传给插件**。自画块没有写回普通设置或丢弃表单草稿的接口。

设置窗拿到插件返回的树后，只在本地把 `watch` 中当前可编辑、校验通过的字符串填入同名 `Field` 的 `Control::Status` 文字。比如 `caption` 能替换，颜色仍由插件定。普通 `text` 节点和输入框不变。密码、文件、文件夹、隐藏或禁用的项不参与，数字、布尔值和数组也不会转成文字。

#### 画面、输入和离页

下面的三个方法放进示例的 `impl Plugin for Label`。`Label` 的 `accent: bool` 标 `#[serde(skip)]`，动作是 `Act::Toggle`。`sample(s)` 检查 `s.point == Point::Settings && s.id == "sample" && s.instance.is_none()`。中英文键见 [zh.toml](examples/settings-view/rust/text/zh.toml) 和 [en.toml](examples/settings-view/rust/text/en.toml)。

```rust
fn view(&self, _: &Surface, env: &Env) -> Node {
    let caption = env.try_setting::<String>("caption").ok().flatten().unwrap_or_default();
    let tone = if self.accent { Tone::Accent } else { Tone::Plain };
    if !["stack", "form", "button"].into_iter().all(|kind| env.supports_node(kind)) {
        return text(caption).tone(tone).into();
    }
    let field = Field::new("caption", env.t("label"), Control::status(caption, tone));
    let title = env.t(if self.accent { "restore" } else { "highlight" });
    column([
        Node::from(form([Section::new(vec![field])])),
        button(title).on(Act::Toggle).into(),
    ]).into()
}

fn act(&mut self, Act::Toggle: Act, cx: &mut Cx<Act>) {
    let Some(surface) = cx.surface().filter(|s| sample(s) && cx.is_visible(s)).cloned() else { return };
    self.accent = !self.accent;
    cx.redraw(&surface);
}

fn visible(&mut self, surface: &Surface, visible: bool, _: &mut Cx<Act>) {
    if sample(surface) && !visible { self.accent = false; }
}
```

示例只有一个入口。有多页时，在 `view` 里也按 `sample(surface)` 分流。用 `env.frame()` 的 `width`、`height` 和 `dark` 适配当前区域。缺控件时上例退回纯文字，只显示插件读到的值。读设置失败时可单独处理 `Err`，提示用户检查类型。

按钮通过 `.on(Act::Toggle)` 送动作。另做临时筛选时可用 `fuyu_plugin::view::input("filter", env.t("filter")).on(Act::Filter)`，补齐文案和枚举分支，改用 `match` 分派动作。通过同样的来源和可见性检查后，用 `cx.value::<String>()` 取输入，缺值或类型不对就忽略。给每个输入框独立的键。设置窗会关掉输入框的自动聚焦。

开始显示时 `visible` 收到 `true`。离页或关窗收到 `false` 时清掉试色和筛选，用 `cx.unwatch(watch)` 撤掉该页的订阅。异步任务要记下原 `Surface`，结果回来再查可见性，丢掉上次打开时的过期结果。重画用动作所属的 `sample`，即使块显示在其他插件页也一样。重新打开时，保存过的文字还在，试色已经清掉。

#### 在块里分页取行

例如 `self.log` 是 `Vec<(String, String)>`，每项放稳定的行 id 和标题。引入 `fuyu_plugin::{Row, RowsRequest}` 和 `fuyu_plugin::view::{list, row_item}`。在 `view` 里用 `list("log", self.log.len() as u32)` 报总数，在同一个 `impl` 里加下面的方法。

```rust
fn rows(&self, request: RowsRequest<'_>) -> Vec<Row> {
    if !sample(request.surface) || request.list != "log" { return Vec::new(); }
    request.range().take(60)
        .filter_map(|i| self.log.get(i as usize))
        .map(|(id, title)| row_item(id.as_str(), title.as_str()))
        .collect()
}
```

从 `from` 开始，不含 `to`，一次最多 60 行。按请求顺序返回，别用页内下标当行 id。只改行内容时用 `cx.only_rows_changed(&surface, "log")`。总数或页头变了就用 `cx.redraw(&surface)`。旧的 `cx.rows_changed` 仍允许其他可见页自动重画。

#### 找不到块或加载失败

1. 运行 `fuyu plugin check <dir>`，按报错下标查 `points` 和 `settings_blocks`。每插件最多 4 个 `settings.page/v2`，接入点 id 各不相同。块的 `view_id` 必须指向本插件的设置接入点，每个点最多配一个块。`swatch` 是块 id，不能与普通设置键、其他块或自动补出的块重名。名字不能为空，也不能带空白或控制字符。
2. 在设置窗核对插件、分组和显示条件。插件没运行时点「启动并重试」。加载失败时看 `fallback` 并点「重试」。先查返回的树有没有重复的输入键、未知根节点或超限内容。分页出错再核对列表 id、区间和行 id。
3. Windows 和 macOS 共用这套接口。热更新后能否原地刷新要另外确认。[离屏示例](examples/settings-view/README.md)画的是 Node 回包，不能证明两端原生窗口的布局、键盘和焦点正常。

## 8. 时间和定时

调用一次 `let t = cx.time();`。用 `t.unix_ms` 记 UTC 时刻，用 `t.local_ms` 算本地日期。后者是有符号毫秒，允许早于 1970 年。时区直接读 `t.utc_offset_minutes` 或 `cx.utc_offset_minutes()`。等待时长用 `Wait.millis`。单独读时间还可以用 `cx.now_ms()` 和 `cx.local_ms()`，二者返回 `u64`。Node 用 `cx.env.time()`，字段是 `unixMs`、`localMs` 和 `utcOffsetMinutes`。前两个用 `bigint`。

页面上走的倒计时用 `time_text`，不需要定时器。要在某个时刻做事，用 `timer/v1`。在 `Cargo.toml` 的 `[package.metadata.fuyu]` 里把它并入 `uses`，例如 `uses = ["timer/v1"]`。下面这行放进 `[dependencies]`，把 `<sdk>` 换成开发包路径。

```toml
fuyu-system-base = { path = "<sdk>/system/base" }
```

| 方法 | 参数 | 说明 |
|---|---|---|
| `every` | `Every { id: String, millis: u64 }` | 大约每隔这么久，最少 1000 毫秒。不保存。常驻任务在 `start` 登记，只给窗口用的等窗口可见再登记 |
| `after` | `After { id: String, millis: u64, notice: Option<Notice> }` | 过这么久响一次，浮屿重启后还在 |
| `ensure` | 同 `after` 的 `After` | 这个 `id` 还在就不动，回 `false`；没有才设。插件起来时重新登记用它 |
| `at` | `At { id: String, at_ms: i64, notice: Option<Notice> }` | 到某个时刻响一次，重启后还在 |
| `cancel` | `Cancel { id: String }` | 撤掉，返回有没有这一条 |
| `now` | `()` | `Now { unix_ms: i64, utc_offset_minutes: i32 }` |

表里是字段速查。这些请求标了 `#[non_exhaustive]`，包外要用构造函数。下面的 `let` 放在函数里，只构造请求。登记和撤销的完整调用见[窗口可见时每秒读一次](#窗口可见时每秒读一次)。

```rust
use fuyu_system_base::timer::{After, At, Cancel, Every};

let every = Every::new("strip.sample".into(), 1_000_u64);
let cancel = Cancel::new(every.id.clone());
let after = After::new("break".into(), 60_000);
let at = At::new("alarm".into(), 1_900_000_000_000_i64);
```

`id` 在插件内共用，长度为 1 到 128 字节。先订 `TimerV1::due()`，只收自己要的 `due.id`。`cx.unwatch` 只退订，停表还要用原 id 调 `cancel`。`Ok(false)` 表示已没有这条定时。

`at_ms` 和 `due` 里的时刻是 `i64`，`cx.now_ms()` 是 `u64`，填的时候写 `as i64`。一个插件最多 256 个定时。

- 同一个 `id` 再登记就是换掉。
- 到点来一个 `due` 事件：`Due { id, seq, due_ms, fired_ms, missed }`，`due_ms` 是该响的时刻，`fired_ms` 是实际响的时刻。插件没在跑时会被叫起来。
- 电脑睡过了、浮屿没开着：醒来或启动后**补响一次**，`fired_ms` 比 `due_ms` 晚。`every` 睡过去几轮也只补一次。
- `missed` 只和 `notice` 有关：设了 `expires_after_ms`、晚得超过它时为 `true`，提醒也不弹。没带 `notice` 的永远是 `false`。
- 在 `start` 里用同一个 `id` 重新登记是安全的：到了点还没送到的那次响照样送到。但 `due` 送到过之后再用这个 `id` 登记，会撤掉还在显示的提示。

### 例子：每天零点清零

```rust
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Node, button, column, metric};
use fuyu_plugin::{Cx, Env, Plugin, Surface};
use fuyu_system_base::timer::{At, Due, TimerV1};
use serde::{Deserialize, Serialize};

const DAY_MS: u64 = 86_400_000;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Water {
    pub cups: u32,
    pub day: u64,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Drank,
    #[serde(skip)]
    Due(Due),
}

impl Water {
    fn today(&mut self, cx: &mut Cx<Act>) {
        let sample = cx.time();
        let local = u64::try_from(sample.local_ms).unwrap_or(0);
        if self.day != local / DAY_MS {
            self.day = local / DAY_MS;
            self.cups = 0;
        }
        let midnight = sample.unix_ms + (DAY_MS - local % DAY_MS);
        let at = At::new("midnight".into(), midnight as i64);
        let timer = cx.service::<TimerV1>();
        cx.send(async move { timer.at(Caller::default(), at).await });
    }
}

impl Plugin for Water {
    type Act = Act;

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(TimerV1::due(), (), Act::Due);
        self.today(cx);
    }

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        column([Node::from(metric(self.cups).unit("杯")), button("记一杯").on(Act::Drank).into()]).into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Drank => {
                self.today(cx);
                self.cups += 1;
            }
            Act::Due(due) if due.id == "midnight" => self.today(cx),
            Act::Due(_) => {}
        }
    }
}

fuyu_plugin::export!(Water);
```

测试里拨时间再让它响：

```rust
use std::sync::Arc;

use fuyu_plugin::Surface;
use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Action;
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use water::{Act, Water};

#[test]
fn starts_over_after_midnight() {
    let timer = Arc::new(FakeTimer::default());
    let mut fake = Fake::<Water>::new().serve::<TimerV1>(timer.clone()).start();
    let page = Surface::page("main");
    fake.act(&page, UserAct::new(Action::of(&Act::Drank)));
    assert_eq!(fake.plugin().cups, 1);
    fake.pass(24 * 3_600_000);
    let due = Due::new("midnight".into(), 1, 0, 0);
    fake.emit(TimerV1::due(), &due);
    assert_eq!(fake.plugin().cups, 0);
    assert!(timer.set_ids().contains(&"midnight".to_owned()));
}
```

### 让主程序替你弹提醒

给 `At` 或 `After` 加上 `.with_notice(Some(notice))`，到点时主程序自己弹一条横幅，插件不用在跑。

```rust
let notice = Notice::new(cx.t("remind.title").to_owned())
    .with_actions(vec![Action::new("done".into(), cx.t("remind.done").to_owned())])
    .with_sound(Some("complete".into()))
    .with_volume(Some(0.35))
    .with_fade_in_ms(20_000)
    .with_repeat(0)
    .with_snooze(true);
```

`Notice` 和 `Action` 在 `fuyu_system_base::timer` 里。上例让 `complete` 循环播放，从静音连续升到原音量的 35%，用时 20 秒。下一遍接着升，不从头算。只调这一声，不动设备总音量。

- `sound` 填内置提示音名，常量在 `fuyu_system_sound::audio::chime` 里。认不出的名字用 `complete`。不填就不播放。
- `volume` 省略时用原音量，`Some(0.0)` 静音。只收 0 到 1 的有限数。`fade_in_ms` 省略或为 0 时直接按目标音量播放。
- `repeat` 是响几遍，1 只响一遍，0 循环到提醒结束，最多 5 分钟。`expires_after_ms` 限制过了多久就不再显示。
- `title` 和 `body` 是标题和正文。`actions` 最多 4 个按钮。用 `cx.watch(TimerV1::acted(), (), Act::Acted)` 接收 `Acted { id, action }`。`snooze` 加一个“稍后”按钮，点它时 `action` 是 `snooze`，5 分钟后按原设置再响。

只是想等一小会儿，比如等用户停下打字，用 `timer.wait(Caller::default(), Wait::new(millis)).await`。到点就返回，最多一小时，不写盘，丢掉那次调用就不等了。测试用 `FakeTimer::waits()` 看等过多久。

### 时区和改时间

初始时区由主程序给。订阅 `cx.watch(TimerV1::clock(), (), Act::Clock)` 后，SDK 收到事件就更新偏移量。只有手上有定时的插件收得到。也可以主动调 `TimerV1` 的 `now`，答复也会更新偏移量。

## 9. 系统服务和插件间调用

### 两种插件能用什么

下表按当前源码核对。主程序和两个开发包都标为 0.1.0，消息协议是 1。没有查到各项首次发布的版本，不能仅凭版本号判断旧包是否支持。Node 开发环境要求 Node 22.12 或更高，运行时还要有可用的 Node 宿主。

| 服务 | Rust 插件 | Node 插件 | 开发包基线 | 入口和限制 |
|---|---|---|---|---|
| `island/v1` | 支持 | 支持 | 0.1.0 | `open` 打开已登记的页，`close` 收起岛。打开设置和独立窗口受用户操作限制 |
| `commands/v1` | 支持 | 支持 | 0.1.0 | `list` 列命令，`run` 执行已登记的命令，查不到回 `not-found` |
| `process/v1` | 支持 | 支持 | 0.1.0 | `run` 直接运行程序，默认 30 秒，最长 600 秒。大答复由 SDK 合并 |
| `clipboard-history/v1` | 支持 | 支持 | 0.1.0 | `get_part` 需要装有提供这个方法的历史插件。受保护的记录不给全文 |
| `db/v1`、`fs/v1`、`blob/v1` | 支持 | 支持 | 0.1.0 | 文件、SQLite 和大数据。单条消息上限 4 MiB |
| `timer/v1`、`net/v1`、`http-server/v1` | 支持 | 支持 | 0.1.0 | 网络请求按段收，`pending` 的分段由 SDK 合并 |
| `clipboard/v1`、`selection/v1`、`apps/v1`、`accessibility/v1` | 支持 | 支持 | 0.1.0 | 可用范围受系统授权和前台程序限制 |
| `paste/v1`、`keyboard/v1` | 支持 | 支持 | 0.1.0 | 打字、按键和向指定窗口粘贴要求用户刚触发（`by_user`），密码框和密码管理器一律拒绝。Mac 要「辅助功能」权限 |

| `pointer-monitor/v1` | 支持 | 支持 | 0.1.0 | 屏幕热区和鼠标移动。`selection/v1` 的 `picked` 事件在 macOS 上要有辅助功能权限 |

Node 用 `cx.service(CommandsV1).methods.run(...)` 调方法，用 `cx.watch(CommandsV1.events.changed, null, ...)` 订阅。方法、状态、事件分别在 `methods`、`states`、`events`，名称相同也互不覆盖。别从 Rust 字段名猜 JSON，按生成的 TypeScript 类型写。

系统服务和插件间调用共用一套写法。先用 `FUYU plugin docs` 找契约。清单的 `uses` 写调用的服务，`provides` 写自己提供的服务。两边都带版本号。

`uses` 不用手填：`plugin build` 从编出的 `.wasm` 里认出用到的服务，补进打包的 `plugin.toml`，不改你的 `Cargo.toml`。手写的保留，只补不删。认的是用 `service!`、`compatible_service!` 声明的契约和主程序自带的契约，自己手写 `impl Contract` 的要手填。建了客户端但一个方法也没调，也会算进去。本指南后面写「`uses` 加某某」的地方，照做或不做都行。

主程序拒绝调用和订阅清单外的服务，错误码是 `undeclared`，说明里写着该补哪个名字，日志里也有一行。自己 `provides` 的服务、`own-settings/v1` 和 `services/v1` 不用声明。这不是权限：想用什么写上就行，没有弹窗。市场和插件详情按 `uses` 用人话列出插件会用到什么。比如要列命令，在 `uses` 加 `"commands/v1"`，依赖 `fuyu-contracts-plugins`，用 `fuyu_contracts_plugins::commands::CommandsV1`。第 6 节有调用说明。

提供服务时实现契约里的 trait，在 `start` 里用 `cx.provide::<契约>(实现)` 登记。实现用 `Arc` 包起来。用 `cx.publish` 发信号。测试里用 `fake.serves()` 看插件登记了什么。

系统服务这样用：

1. 在 `[dependencies]` 加对应的包：`fuyu-system-<组> = { path = "<sdk>/system/<组>" }`。
2. `let service = cx.service::<某某V1>();`
3. 调方法的第一个参数固定是 `Caller::default()`。用 `cx.run`（要结果）或 `cx.send`（不要结果）跑。任务是 `async move`，要用到的数据先拷出来，不能借 `self`。
4. 订阅在 `start` 里写 `cx.watch(某某V1::信号(), (), Act::某个)`。

服务实现可以在启动时拿一份 `cx.handle()`。它的 `time()` 和 `now_ms()` 跟插件共用时钟。要读写插件状态，在内部动作枚举里加 `#[serde(skip)] Read(Reply<u64>)`。服务里调用 `handle.request(Act::Read).await`。在 `act` 里用 `reply.send(Ok(self.count))` 回答。丢掉答复会返回 `cancelled`。要放弃已撤销的工作，先查 `reply.cancelled()`。

调用失败会返回 `Failure`。用 `code` 判断原因，`message` 给人看。读参数失败是 `bad-params`，读答复或分段失败是 `bad-result`。缺系统授权时还可以读 `permission`。主程序没提供这个服务时，`code` 是 `not-ready`。

一次调用默认最多等 30 秒。契约里写了 `, within <秒数>` 的方法按指定时限执行。`NetV1` 的 `request`、`download` 和 `ProcessV1` 的 `run` 都是一小时。自己的契约也能写 `async fn translate(Translate) -> Translated, within 120;`。在处理别人的调用时去调别的服务，两边的时限取短的。

| 服务 | 组 | 契约 | 测试里的假实现 |
|---|---|---|---|
| 定时（第 8 节） | `base`（模块 `timer`） | `TimerV1` | `FakeTimer`：`set_ids()`、`set_now(Now)` |
| 联网、下载和网络状态（第 10 节） | `net`（`net`） | `NetV1` | `FakeNet` 的 `answer`、`asked()`、`answer_download`、`downloads()` |
| 本机管道和域套接字（第 10 节） | `net`（`ipc`） | `IpcV1` | `FakeIpc` 的 `keeping`、`serve`、`serve_other_user`、`refuse`、`send`、`cut`、`release`、`take_writes()` |
| 摘要、签消息、随机字节 | `machine`（`crypto`） | `CryptoV1` | `FakeCrypto` 的 `all()` |
| 系统通知 | `integration`（`notify`） | `NotifyV1` | `FakeNotify` 的 `set_quiet`、`posted()` |
| 系统外观 | `integration`（`appearance`） | `AppearanceV1` | `FakeAppearance` 的 `set` |
| SQLite | `data`（`db`） | `DbV1` | `FakeDb`：`answer(Page)`、`ran()` |
| 找文件、读大日志 | `data`（`scan`） | `ScanV1` | `FakeScan`：`answer_tree`、`answer_lines`、`answer_stream_lines`、`asked_stream_lines()` |
| 打开网址和文件、登记打开方式 | `integration`（`shell`） | `ShellIntegrationV1` | `FakeShellIntegration`：`opened()`、`revealed()`、`osd_hidden()`、`registered()` |
| 音量和声音 | `sound`（`audio`） | `AudioV1` | `FakeAudio`：`set_output(Volume)`、`set_outputs(Vec<Output>)`、`for_clicks()`、`default_output()`、`playing()` |
| 录麦克风声音 | `sound`（`record`） | `AudioRecordV1` | `FakeAudioRecord`：`set_unsupported`、`set_permission_denied`、`set_recorded`、`finish`、`active()` |
| 显示器、亮度、截图 | `capture`（`screen`） | `ScreenV1` | `FakeScreen`：`set_displays`、`set_reading`、`set_windows`、`set_color`、`captures()` |
| 录屏 | `capture`（`record`） | `ScreenRecordV1` | `FakeScreenRecord`：`set_unsupported`、`set_system_audio_unsupported`、`set_permission_denied`、`set_recorded`、`advance`、`finish`、`active()` |
| 摄像头麦克风、大写键 | `machine`（`device`） | `DeviceV1` | `FakeDevice`：`set(InUse, 大写, 数字)`、`set_peripherals(Vec<Peripheral>)` |
| 运行程序、常驻程序 | `machine`（`process`） | `ProcessV1` | `FakeProcess`：`answer(…)`、`ran()`、`keeps()`、`let_go_of()`、`end_kept(名字, 码)` |
| 睡眠、锁屏、空闲、电源 | `machine`（`power`） | `PowerV1` | `FakePower`：`set_locked`、`set_battery`、`set_idle_seconds`、`set_idle_millis`、`for_clicks()`、`actions()` |
| 处理器、内存、显卡、网速、最占的程序 | `machine`（`sysinfo`） | `SysinfoV1` | `FakeSysinfo`：`set_base`、`set_gpu`、`set_programs`、`set_disk`、`set_battery`、`asked()` |
| U 盘和移动硬盘 | `machine`（`volumes`） | `VolumesV1` | `FakeVolumes`：`set(Option<Vec<Volume>>)`、`asked()` |
| 焦点控件 | `desktop`（`accessibility`） | `AccessibilityV1` | `FakeAccessibility`：`set_focused(…)` |
| 系统权限 | `desktop`（`permission`） | `OsPermissionV1` | `FakeOsPermission`：`set(名, 目标, State)`、`opened()` |
| 别的程序的窗口 | `desktop`（`windows`） | `WindowsV1` | `FakeWindows`：`set_windows`、`places()`、`states()`、`refuse_places(…)` |
| 前台程序、已装的程序 | `desktop`（`apps`） | `AppsV1` | `FakeApps`：`set_front(…)`、`set_installed(…)`、`set_info(…)`、`set_running(…)`、`launched()`、`launches()`、`activated()` |
| 选中的文字 | `input`（`selection`） | `SelectionV1` | `FakeSelections`：`answer(Selection)` |
| 粘贴、向指定窗口粘贴和打断 | `input`（`paste`） | `PasteV1` | `FakePasting`：`for_clicks()`、`answer(Pasted)`、`aim`、`asked()`、`pasted_to()`、`keys_sent()` |
| 逐字打字和发按键 | `input`（`keyboard`） | `KeyboardV1` | `FakeKeyboard`：`for_clicks()`、`for_macos()`、`answer`、`typed()`、`tapped()` |

| 屏幕热区、鼠标移动 | `input`（`pointer`） | `PointerMonitorV1` | `FakePointerMonitor`：`regions()`、`regions_of(插件)`、`refuse(…)` |
| 全局快捷键 | `input`（`hotkey`） | `HotkeyV1` | `FakeHotkey`：`held()`、`set_taken(键)` |

类型都在 `fuyu_system_<组>::<模块>` 里，例如 `fuyu_system_integration::shell::{Open, ShellIntegrationV1}`。下面是每个方法收什么、给什么；`()` 是直接传 `()`。两个 `Open`（打开网址、打开数据库）和联网的 `Request`、定时的 `Notice` 带 `Default`，可以只填要的字段，其余 `..Default::default()`。

### 自己定义服务，给别的插件用

别的插件（Rust 或 Node 写的都行）能调你的方法、订阅你的状态和事件。服务名写成 `@作者/名字/v1`，名字只用小写字母、数字和连字符。不带 `@` 的名字留给浮屿自带的服务，打包时会拒绝认不出的名字。提供方在清单写 `provides`，调用方写 `uses`。Windows 和 macOS 都支持。

用 `fuyu_plugin::service!` 声明契约。调用方要用同一个插件外的契约时，照着抄一份声明即可，对得上的是服务名、方法名和 JSON 字段。

```rust
#[derive(Serialize, Deserialize)]
pub struct Add { pub by: u32 }
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Tally { pub total: u32 }

fuyu_plugin::service! {
    pub trait RustTally as RustTallyV1 = "@demo/rust-tally/v1" {
        async fn add(Add) -> Tally;
        state total -> Tally;
    }
}
```

提供方在 `start` 里 `cx.provide::<RustTallyV1>(…)`，调用方 `cx.service::<RustTallyV1>()`，写法和系统服务一样。对方是 Node 插件时：

- 字段名按写出来的样子上线，两边要一字不差。没有参数或返回值写 `()`，Node 那边是 `null`。
- 超过 2^53 的整数到了 Node 是 `bigint`。带参订阅按参数的 JSON 文本匹配，参数里别用小数。
- 慢方法两边都要写时限：这边 `, within 120`，Node 那边 `budgetMs: 120000`。
- 提供方停用或没装，调用回 `not-ready`。两个插件提供同一个名字时只认排在前面的那个（一般是先装的），设置里目前没有切换的地方，所以名字里的作者段写自己的。

完整的两插件互调见[示例](examples/service-call/README.md)。测试里用 `fake.call_service("@demo/rust-tally/v1", "add", &json!({ "by": 1 }))` 扮演调用方，拿回答复。

### 先查服务，再决定要不要显示按钮

把 `services/v1` 写进 `uses`。Rust 用 `fuyu_contracts_plugins::services::ServicesV1`。先 `cx.watch(ServicesV1::changed(), (), Act::Changed)`，再调 `resolve(Caller::default(), vec!["example/v1".into()])` 取快照。Node 用 `cx.watch(ServicesV1.events.changed, null, onChange)` 和 `cx.service(ServicesV1).resolve(['example/v1'])`。

每项按请求顺序返回 `name`、`provider`、`phase`、`revision` 和 `methods`。系统提供的写 `fuyu`。查不到方法表时写 `unknown`。只有完整名字和版本都对得上才算提供。`uses` 只说明想用。

| phase | 建议 |
|---|---|
| missing | 没有这个版本，隐藏按钮或提示安装 |
| off | 提供方未启用，提示去插件列表启用 |
| starting | 等启动完成或更新完成 |
| ready | 可调用，包括能按需唤醒的插件 |
| failed | 提供方出错，提示查看插件详情 |

`changed` 带 `revision` 和可能变化的 `names`。空列表、跳号或漏事件时重取整个快照。旧快照晚到就丢掉。查询不会唤醒目标。真正调用时仍要处理 `not-ready`、目标离开和方法缺失，主页面照常打开。

### 给别的插件写子插件

清单里写 `part_of = "@作者/主插件"`，这个插件就成了它的子插件。谁都能写，主插件不用先登记。

- 设置和市场把子插件收在主插件名下，不单独占一行。每个子插件仍有自己的开关、设置和版本。
- 主插件没装或关着时子插件不启动，主插件再打开时接着跑。子插件改过别的程序的配置，会随主插件关掉一起还原。
- 只有一层：写了 `part_of` 的插件不能再写 `parts`。
- 主插件和子插件之间照常走服务和事件，没有别的通道。主插件在自己的契约里说清子插件要交什么。`commands/v1` 的 `plugins` 会给出每个插件的 `part_of`，主插件据此知道装了哪些。

### 要别的插件配合

`uses` 里有些服务是别的插件提供的，没装时调用会回 `not-ready`。用户只看得到功能没反应，所以在清单里说清楚缺了会怎样：

```toml
uses = ["media/v1", "ai/v1"]
requires = ["media/v1"]
better_with = [
  { service = "ai/v1", zh = "让 AI 解释歌词", en = "Let AI explain the lyrics" },
]
```

- `requires`：离了它什么都做不成。从市场装时，还没有插件提供的，浮屿找一个提供它的插件先装上；官方插件直接一起装，别人做的先问用户。
- `better_with`：少了它只是少一项功能。写一句有了它能多做什么，市场和插件详情列在「配合使用」下面，用户点一下就能装。
- 都写服务名，不写插件名：谁提供都算数。名字要在 `uses` 里，不能是自己 `provides` 的，也不用写浮屿自带的。
- 子插件不用把主插件的服务写进来，`part_of` 已经说明了；单独装子插件时会先装主插件。
- 写了 `requires` 代码里照样要处理 `not-ready`：提供它的插件随时可能被关掉。

### 接一家 AI 代理

`FUYU plugin new <文件夹> --template agent` 生成一个能编的适配插件。它是 `@fuyu/agents`（AI 会话）的子插件，不画任何界面：会话清单、审批卡、提问、提醒、历史和「接上」「断开」按钮都由「AI 会话」画。

适配插件只实现 `fuyu-libs-agents` 的 `Harness`：

| 要写的 | 说明 |
|---|---|
| `AGENT`、`name` | 代理的代号和显示的名字。代号还要写进清单的 `hooks` |
| `CHANNELS` | 钩子走哪几路：`status` 报状态，`approval` 等审批，`ask` 等回答 |
| `path` | 钩子写进哪个配置文件，依次看用户选的文件夹、环境变量、用户目录 |
| `check`、`install`、`uninstall` | 看、写、撤钩子。JSON 配置用 `hookfile::Shape`，它保留用户自己的钩子，撤掉时原样还回去 |
| `body` | 把钩子发来的内容换成 Claude Code 的叫法。格式一样的不用写 |
| `answer` | 审批结果怎么写给代理。读法和 Claude Code 一样的用 `like_claude`；不支持审批的把 `APPROVES` 写成 `false` |
| `chats`、`record` | 钩子说得不够时，从代理存在磁盘上的记录补标题和状态 |

`Desk<你的类型>` 就是整个插件。用户在卡上点「允许」时由主程序核对，适配插件自己放行不了。

代理没有钩子、要自己连服务的，直接调 `agents.harness/v1`：`describe` 报名字（`hooks` 给 `Hooks::Unneeded`），`put` 交会话，`approvals` 交等着的请求，收到 `decide` 就答复并回 `answered`，收到 `wanted` 时全部重交一遍。Node 插件也走这条。Node 目前没有画好的审批作答通道，只交会话。

### AI 会话流、工具输出和新建会话

AI 会话契约在 `fuyu-contracts-agents`（清单写 `agents.transcript/v1`、`agents.control/v1`），Windows 和 macOS 共用同一套契约，没有平台不支持的项。运行期由会话插件提供：提供方未启用时回 `not-ready`，旧提供方还没实现某个新方法时回 `unsupported`。

- **实时流与追加记录**（`TranscriptV1`）：按会话 `Key::new(agent, id)` 定向订阅，只收这一个会话的消息。`cx.watch(TranscriptV1::stream(), key.clone(), Act::Piece)` 收正在生成的 `Piece`（`stream_id`、`seq`、`phase` 为 `Delta` / `Done` / `Abort`、`text`、`thinking`；`replace` 为真时替换本轮已显示内容，否则往后接）；`cx.watch(TranscriptV1::appended(), key.clone(), Act::Entry)` 收落盘的 `Entry`。不看这个会话时用 `cx.unwatch` 退订。
- **工具输出**（`TranscriptV1`）：调 `transcripts.tool_output(Caller::default(), ToolAsk::new().with_agent(agent).with_id(id).with_call_id(call_id).with_max_bytes(65_536))`，返回 `ToolOutput`（`found`、`output`、`total_bytes`、`cut`、`missing`）。
- **新建会话**（`ControlV1`）：先调 `control.new_session_options(Caller::default(), NewSessionAsk::new())` 取可选目录 `dirs`、可用代理 `agents`（含 `permission_modes`、`effort_options`）与限流 `limits`；再调 `control.start_session(Caller::default(), StartSession::new().with_agent(agent).with_dir_id(dir_id).with_text(prompt))` 启动会话，返回 `StartedSession`。
- **发带参信号与假实现**：提供服务的插件在 Rust 用 `cx.publish_for(TranscriptV1::stream(), key, &piece)`，在 Node 用 `cx.publish([TranscriptV1.events.stream, key], piece)`。测试挂 `FakeTranscripts`（`set_tool_output`、`tool_asked`）和 `FakeControl`（`set_new_session_options`、`answer_start_session`、`options_asked`、`started_sessions`），带参事件用 `fake.emit_for(TranscriptV1::stream(), key, &piece)` 触发。

### 计时、番茄钟、倒数日和世界时钟

四个共享契约都在 `fuyu-contracts-planner`（`Cargo.toml` 加 `fuyu-contracts-planner = { path = "<sdk>/contracts/planner" }`，清单 `uses` 按需写服务名）。Windows 和 macOS 共用同一套契约，没有不支持的平台；运行期需装有并启用提供对应服务的插件，否则调用回 `not-ready`。**目前还没有任何插件提供这四个服务**：契约和假实现可以用来写代码和测试，装到主程序里调用只会一直回 `not-ready`。

| 服务 | 模块与契约 | 调用与事件 | 假实现 |
|---|---|---|---|
| `timers/v1` | `timers::TimersV1` | `list`、`start`、`pause`、`resume`、`extend`、`remove`、`dismiss_ringing`、`adopt`；事件 `changed`、`due` | `FakeTimers`（`set_now_ms`、`advance_ms`、`set`、`timers`） |
| `pomodoro/v1` | `pomodoro::PomodoroV1` | `status`、`today`；事件 `changed`（阶段或轮数变化才发，不每秒发） | `FakePomodoro`（`set_status`、`set_today`） |
| `countdowns/v1` | `countdowns::CountdownsV1` | `list`、`primary`（置顶或最近一条，含公历/农历与 `days_left`）；事件 `changed` | `FakeCountdowns`（`set`、`set_items`） |
| `world-clocks/v1` | `clocks::WorldClocksV1` | `cities`、`focused`（关注城市、`time_format` 与 `show_seconds`）；事件 `changed` | `FakeWorldClocks`（`set`、`set_cities`） |

- `timers/v1` 最多同时留 12 条（超限回 `limit`），倒计时和加时须在 1 秒到 24 小时之间（越界回 `bad-duration`）。插件传 `Start::countdown(ms).with_hidden(true)` 可建隐藏倒计时，不进计时页和收起条，到点只发 `due`。插件只能暂停、继续、加时和删除自己建的计时：动别人的计时在 `pause`/`resume`/`extend` 回 `not-found`，在 `remove` 回 `false`。
- `pomodoro::Status::remaining_at(now_ms)` 和 `timers::Timer::remaining_at(now_ms)` 可直接按当前毫秒推算剩余时间，不用每秒轮询提供方。测试里用 `Fake::serve::<TimersV1>(Arc::new(FakeTimers::default()))` 等挂假实现，用 `fake.emit(PomodoroV1::changed(), &status)` 推送事件。

```rust
use fuyu_contracts_planner::pomodoro::{Pomodoro, PomodoroV1};
use fuyu_contracts_planner::timers::{Start, Timers, TimersV1};

let timers = cx.service::<TimersV1>();
let pomodoro = cx.service::<PomodoroV1>();
cx.watch(PomodoroV1::changed(), (), Act::PomodoroChanged);
cx.run(async move {
    let _ = timers.start(Caller::default(), Start::countdown(1_500_000).with_hidden(true)).await?;
    pomodoro.status(Caller::default(), ()).await
}, Act::Loaded);
```

### 通知和消息

`fuyu-system-integration` 的 `notify/v1` 可以查看通知访问状态、列来源和订阅其他程序的通知。发送原生通知见本节的「系统通知」。用 `FUYU plugin docs notify` 看参数。要把消息交给浮屿的消息插件，用 `messages/v1` 的 `post(Post)`。定时弹横幅见第 8 节。

只想发系统通知时，在 `uses` 加 `notifications/v1`。Rust 从 `fuyu_contracts_plugins::notifications` 引入 `NotificationsV1`、`Show`、`Action`。先订阅 `NotificationsV1::acted()`，再调 `show(Caller::default(), show)`。Node 写法如下。

```js
const notices = cx.service(NotificationsV1)
cx.watch(NotificationsV1.events.acted, null, ({ id, action, seq }) =>
  ({ type: 'pressed', id, action, seq }))
cx.run(notices.show({
  id: 'finished', title, body, actions: [{ label, action: 'open' }], replace: true
}), result => ({ type: 'delivery', result }))
```

- 每次最多两个按钮。`replace` 默认关，同名仍在就回 `conflict`。开了会先撤旧通知。关闭自己的通知用 `close(Caller::default(), id)` 或 `notices.close(id)`。
- 系统确认后回 `shown`。勿扰、关了打扰、系统拒绝或迟迟没有回音时回 `unavailable`。锁屏不算，见下一条。同一插件的同一 id 同时只走一个出口。每个插件最多保留 50 条活动通知和待确认点击，合计到上限时先关闭不用的通知。岛内仍用 `cx.banner`。普通定时继续用 `timer.due` 和 `timer.acted`。
- 锁屏时照常送达，回 `shown`。无法确认锁没锁屏时按锁着处理。锁着时没有按钮；系统设置不让锁屏显示内容时，标题只剩插件名，正文换成浮屿自己的一句话。Mac 一律按不让显示处理。确认解锁后，浮屿把原来的文字和按钮静默换回去，不再弹出。锁着时只收点正文，按钮的点击丢弃。插件不用做任何事。测试用 `fake.set_locked(true)`。
- `acted` 只给原插件。点正文时 `action` 为空，按钮给原来的动作名。`seq` 对应回执的 `revision`。晚到的旧按钮会被丢弃。插件没收完就退出，下次订阅时补送。要跨崩溃去重，请随业务状态记下已处理的 `seq`。
- Rust 测试挂 `FakeServices`、`FakeIntents`、`FakeNotifications`，用 `fake.emit` 发变化和点击。Node 测试用 `const bus = new FakeBus(host)`，在 `host.start()` 前设置 `bus.targets` 和 `bus.setService(...)`，用 `bus.press(id, seq, action)` 模拟点击。

### 用按钮打开系统文件选择框

[三按钮示例](examples/dialog/src/lib.rs)只在一页显示结果。要同时开两份侧栏，按[自己的窗口](#自己的窗口)和 [Rust 清单](examples/window-control/README.md#rust-插件)改 `Cargo.toml`。

- 在 `[package.metadata.fuyu]` 保留岛页 `main`，只加一条普通窗口 `plugin-window/v1`，id 为 `doc`。把 `"island/v1"` 和 `"dialog/v1"` 都并入 `uses`。
- 在 `[dependencies]` 保留 `fuyu-plugin` 和开了 `derive` 的 `serde`。加上 `fuyu-contracts-island = { path = "<sdk>/contracts/island" }` 和 `fuyu-system-integration = { path = "<sdk>/system/integration" }`。把 `<sdk>` 换成自己的 SDK 路径。
- 复制[三按钮文案](examples/dialog/text/)。给 `text/zh.toml` 加 `open = "打开两扇窗"` 和 `timeout = "选择超时"`，给 `text/en.toml` 加 `open = "Open both windows"` 和 `timeout = "Selection timed out"`。

用下面这份替换 `src/lib.rs`，只导出一次。岛页按钮打开默认窗 `doc` 和具名窗 `doc#two`。每扇窗的 `view` 只读自己的提示。

```rust
use std::collections::BTreeMap;
use fuyu_contracts_island::{IslandV1, OpenInstance, OpenWindow};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts, api::Caller, view};
use fuyu_system_integration::dialog::{Dialog, DialogV1, OpenFiles, SaveFile};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Sample {
    #[serde(skip)]
    next: u64,
    #[serde(skip)]
    pending: BTreeMap<Surface, u64>,
    #[serde(skip)]
    status: BTreeMap<Surface, String>,
}

#[derive(Serialize, Deserialize)]
enum Pick { Files, Folder, Save }

#[derive(Serialize, Deserialize)]
enum Act {
    Open,
    Choose(Pick),
    Answer(Surface, u64, Result<Option<usize>, Failure>),
}

impl Plugin for Sample {
    type Act = Act;
    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point != Point::Window {
            return view::button(env.t("open")).on(Act::Open).into();
        }
        let mut rows = vec![
            Node::from(view::button(env.t("files")).on(Act::Choose(Pick::Files))),
            view::button(env.t("folder")).on(Act::Choose(Pick::Folder)).into(),
            view::button(env.t("save")).on(Act::Choose(Pick::Save)).into(),
        ];
        if let Some(text) = self.status.get(surface) {
            rows.push(view::text(text).into());
        }
        view::column(rows).into()
    }

    fn visible(&mut self, surface: &Surface, shown: bool, _: &mut Cx<Act>) {
        if !shown {
            self.pending.remove(surface);
            self.status.remove(surface);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Open => {
                let island = cx.service::<IslandV1>();
                cx.send(async move {
                    island.open_window(Caller::default(), OpenWindow::new("doc".into())).await?;
                    let second = OpenInstance {
                        window: "doc".into(), instance: Some("two".into()), at: None,
                    };
                    island.open_instance(Caller::default(), second).await
                });
            }
            Act::Choose(pick) => {
                let Some(source) = cx.surface().cloned() else { return };
                if source.point != Point::Window || !cx.is_visible(&source) { return; }
                if self.pending.contains_key(&source) { return; }
                let Some(n) = self.next.checked_add(1) else { return };
                self.next = n;
                self.pending.insert(source.clone(), n);
                self.status.remove(&source);
                let dialog = cx.client::<DialogV1>();
                let caller = Caller::default();
                let save = SaveFile::new(cx.t("suggested"));
                cx.run(async move {
                    match pick {
                        Pick::Files => {
                            let files = dialog.open_files(caller, OpenFiles::new().with_multiple(true)).await?;
                            Ok(files.map(|paths| paths.len()))
                        }
                        Pick::Folder => Ok(dialog.open_folder(caller, ()).await?.map(|_| 1)),
                        Pick::Save => Ok(dialog.save_file(caller, save).await?.map(|_| 1)),
                    }
                }, move |result| Act::Answer(source, n, result));
            }
            Act::Answer(source, n, result) => {
                if self.pending.get(&source) != Some(&n) { return; }
                self.pending.remove(&source);
                if !cx.is_visible(&source) { return; }
                let text = match result {
                    Ok(Some(count)) => cx.tf("selected", &[("count", &count)]),
                    Ok(None) => cx.t("cancelled").to_owned(),
                    Err(e) if e.is("busy") => cx.t("busy").to_owned(),
                    Err(e) if e.is("timeout") => cx.t("timeout").to_owned(),
                    Err(e) if e.is("cancelled") => return,
                    Err(_) => cx.t("failed").to_owned(),
                };
                self.status.insert(source, text);
            }
        }
    }
}

fuyu_plugin::export!(Sample);
```

**哪些会存档**　`next`、`pending`、`status` 各有 `#[serde(skip)]`，这份示例只序列化出 `{}`。已有插件要保留需要保存的偏好字段。三个按钮只把数量、取消或错误交回 `act`，不存路径。

**结果回哪扇窗**　任务回来时 `cx.surface()` 为空。`Act::Answer` 带回点击时的整个 `Surface`（`point`、完整 `id`、`instance`）和操作编号。先比编号，再删等待。隐藏只清这一窗的等待和提示，保留全插件递增的 `next`。

**用假主程序看两份**　下面一段放在本机测试函数里。[单窗示例](examples/dialog/src/tests.rs)用 `FakeDialog::for_clicks()` 按顺序给答复。挂到 `serve` 的实现要[当场回答](plugin/src/fake.rs#L320-L329)。要让第一单晚回，直接启动假主程序，用 [`calls`、`fail` 和 `reply`](plugin/src/fake.rs#L665-L678) 按调用 id 答复。给 [`show` 和 `hide`](plugin/src/fake.rs#L416-L423) 传窗口引用。具名窗的 `#two` 已在 id 里。

```rust
let mut host = fuyu_plugin::fake::Fake::<Sample>::new().start();
let a = Surface::new(Point::Window, "doc");
let b = Surface::new(Point::Window, "doc#two");
host.show(&a);
host.show(&b);
host.click(&a, "选文件");
let a1 = host.calls().last().expect("A1").id;
host.click(&b, "选文件");
let b2 = host.calls().last().expect("B2").id;
host.fail(b2, "busy", "busy");
host.hide(&a);
host.show(&a);
host.click(&a, "选文件");
let a3 = host.calls().last().expect("A3").id;
host.reply(a1, &Some(vec!["C:/照片/甲.png"]));
host.reply(a3, &None::<Vec<String>>);
println!("{:?} {:?}", host.texts(&a), host.texts(&b));
host.hide(&a);
host.hide(&b);
```

**推演晚回**　A1 发起，B2 收到 `busy`，只有 B 显示「请先关掉上一个选择框」。隐藏 A，再同名重开。用户发起 A3 后，A1 才回到 `act`。旧成功、取消和错误都因编号不符被丢掉，A3 仍在等。最后用户取消 A3，A 显示「已取消」，B 的提示不变。这里的调用 id 由假主程序记录，和插件的操作编号分开。真机上若旧系统框还开着，A3 自己也可能收到 `busy`。

选目录和选保存位置都返回 `Result<Option<String>, Failure>`。建议名 `suggested` 只给文件名。选好位置后还要另行写入，写入成功才算保存成功。见[选择框专题](../../../docs/plugins/next/dialog.md)。

- 在按钮的 `act` 里直接发起。主程序填写调用者，只认 10 秒内的用户动作。动作缺失、过期或缺插件身份报 `unsupported`。三个方法各最多等 300 秒，上层时限可能更短，超时报 `timeout`。
- `Ok(None)` 是用户取消。已有插件选择框时新请求报 `busy`，不排队。服务或窗口不可用、界面断开可报 `not-ready`。停用或重载会取消等待（`cancelled`），旧实例未必收到回调。丢弃等待中的调用也会撤销请求。
- 系统框不保证挂在发起窗口。关窗或停用后它可能还开着，关掉前其他请求仍可能报 `busy`。别自动重试，也别把旧答复交给新实例。
- 返回绝对路径。Windows 保留盘符和网络路径开头的双斜杠，如 `C:/照片/甲.png`、`//nas/共享/甲.png`。Mac 能否选文件包由系统决定，返回的 `.app` 路径不展开。超过 256 项或路径合计超过 512 KiB（UTF-8）整批报 `too-large`。对照 [Rust 契约](system/integration/src/dialog.rs)和 [Node 写法](node/GUIDE.md#用按钮打开系统文件选择框)。

### 把文件拖出去 `DragV1`

列表的行、宫格的格子带了 `.files(..)` 就能直接拖走，不用这个服务。要从别处拖（画布上画的卡片、缩略图），在左键还按着的时候调它。清单里写 `uses = ["drag/v1"]`，依赖加 `fuyu-system-input = { path = "<sdk>/system/input" }`。

| 方法 | 参数 | 返回 |
|---|---|---|
| `start` | `DragFiles::new([完整路径])`：文件或文件夹。有一个是相对路径或不存在就整次失败（`bad-params`），什么都不拖 | 拖完才答 `DragOutcome` |

- `Dropped`：别的程序收下了。是复制还是只要了路径不知道，所以别删用户的文件。
- `Cancelled`：没送到。按了 Esc、松在不收文件的地方、松在浮屿自己的窗口上。
- `NotHeld`：左键没按在浮屿的窗口上，没开始拖。`Busy`：上一次拖还没完。
- 只支持 Windows 和 macOS。最多等 600 秒。

```rust
use fuyu_system_input::drag::{DragFiles, DragOutcome, DragV1, Dragging};
use fuyu_view::{CanvasPhase, CanvasPoint};

Act::Pull => {
    if cx.value::<CanvasPoint>().is_some_and(|point| point.phase == CanvasPhase::Start) {
        let drag = cx.service::<DragV1>();
        let files = DragFiles::new([self.shot.clone()]);
        cx.run(async move { drag.start(Caller::default(), files).await }, Act::Pulled);
    }
}
```

`Act::Pulled` 带回 `Result<DragOutcome, Failure>`，只有 `Ok(DragOutcome::Dropped)` 算拖成功。画布在点击时（松手以后）调就晚了。

**假主程序**用 `FakeDragging`：`answer(DragOutcome::Dropped)` 排一个答复，`asked()` 看要拖过哪些文件，没排答复时答 `Cancelled`。

### 打开网址和文件 `ShellIntegrationV1`

| 方法 | 参数 | 返回 |
|---|---|---|
| `open` | `Open { target: String }`：网址（`https://…`、`mailto:…`）或本机文件、文件夹的绝对路径；会运行程序的文件会被拒 | `()` |
| `reveal` | `Reveal { paths: Vec<String> }`：打开这些文件、文件夹所在的文件夹并选中它们。同一文件夹的一起选中，不同文件夹各开一个窗口。有一个不存在就整次失败（`not-found`）、一个窗口都不开 | `()` |
| `hide_system_osd` | `HideOsd { hidden: bool }`：藏掉系统自己的音量、亮度浮层，只在 Windows | `()` |

```rust
let shell = cx.service::<ShellIntegrationV1>();
cx.send(async move { shell.open(Caller::default(), Open { target: url, ..Open::default() }).await });
```

### 登记链接和文件的打开方式

先按第 6 节在清单里写好 `opens_links` 和 `opens_files`。只有用户点了登记按钮，才调用 `ShellIntegrationV1`。下面假设插件接收 `fuyu://` 链接和 `.fuyuaction` 文件。

```rust
let shell = cx.service::<ShellIntegrationV1>();
cx.send(async move {
    shell.url_scheme(Caller::default(), "fuyu".into()).await?;
    shell.file_types(Caller::default(), vec![".fuyuaction".into()]).await
});
```

浮屿只接 `fuyu` 协议。文件后缀要带点，一次最多 16 个。`.json` 和能运行的文件不能登记，回 `invalid`。插件必须是内核实际会交给的接收方。登记只把浮屿列为打开方式，不改默认程序。Windows 需要这份浮屿已经登记为正式版，新增的打开方式随插件停用撤销。Mac 只能重新登记当前应用包声明过的协议和文件类型。系统不支持、没声明、调用来自后台或会改掉默认程序，都回 `unsupported`。测试用 `FakeShellIntegration::registered()` 看记录。

Windows 上哪些后缀能登记：

- 用户给这种文件选过默认程序，或者除浮屿外至少有两个程序能打开它，才能登记。没有别的程序时列上浮屿，浮屿会变成默认程序；只有一个时列上，那个程序就不再是默认程序。
- 一次登记几个后缀，有一个不能登记就全部不登记。
- 插件自己专有的后缀没有例外，浮屿分不出它和「这台电脑没装能打开它的程序」。这类文件可以让用户拖进岛上收文件的页。
- `.fuyuaction` 是浮屿自己的格式：已经由浮屿打开时直接算成功，没有程序能打开时也能登记。
- 每次启动重新判断，不再符合的会撤掉。

### 系统外观

用 `fuyu_system_integration::appearance` 的 `AppearanceV1`。只查一次可以调 `current`，也能单问 `theme`、`accent` 或 `locale`。

```rust
let watch = cx.watch(AppearanceV1::changed(), (), Act::Look);
```

`Act::Look` 收到一份完整的 `Look`。先发当前值，之后每两秒看一次，有变化才发。注意 `reduce_motion` 和 `high_contrast`。强调色是 RGB 整数，没读到时为空。不用了就 `cx.unwatch(watch)`。测试时用 `FakeAppearance::set` 设查询结果，用 `fake.emit(AppearanceV1::changed(), &look)` 发变化。

### 系统通知

用 `fuyu_system_integration::notify` 的 `NotifyV1`。先用 `cx.watch(NotifyV1::pressed(), (), Act::Pressed)` 接点击。收到的 `Pressed` 里，`id` 是通知编号，`button` 是按钮编号，点正文时为空。

```rust
use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_integration::notify::{Button, Notify, Post};

async fn remind(notify: &dyn Notify, title: String, label: String) -> Result<(), Failure> {
    let post = Post {
        id: "report".into(), title,
        buttons: vec![Button { id: "open".into(), label }],
        ..Post::default()
    };
    notify.show(Caller::default(), post).await
}
```

`quiet_state(Caller::default(), ())` 只查发送权限、勿扰和锁屏隐藏状态。留空表示系统没告诉浮屿。`access` 和 `ask` 管的是读别人的通知。Mac 也能用 `os-permission/v1` 查 `notifications`。只有用户操作触发的首次 `show` 才会申请授权。收到 `os-permission` 时，在用户操作后提示用户，并用 `os-permission/v1` 的 `open_settings` 打开系统设置的通知页（Windows 和 Mac 都支持）。

同一编号再发会替换。用 `update` 传整条新内容，找不到回 `not-found`。用 `close(Caller::default(), "report".into())` 撤掉。停用时会撤掉本插件的通知。每个插件最多保留 64 条，每条最多三个按钮。图片只在用户操作时传本机绝对路径，用 PNG、JPEG 或 GIF，Mac 上限 8 MiB。测试可用 `FakeNotify::set_quiet`、`set_locked`、`posted()` 和 `fake.emit(NotifyV1::pressed(), &pressed)`。

要三个按钮或配图就用 `notify/v1`；`notifications/v1` 最多两个按钮、不带图。

- **休眠后点击**：在 `start` 里订阅 `pressed`。插件休眠时点了通知，照样送到并叫醒它。浮屿退出前发的通知，重开后点了收不到。
- **换包作废**：点击只送给发这条通知的那次安装。插件更新或重装后，旧通知点了就撤掉，不送给新包。
- **锁屏**：锁着或读不到锁屏状态时照常送达，但没有按钮。系统设置不让锁屏显示内容时（Mac 一律不让），标题换成插件名、正文换成浮屿的一句话，不带图。确认解锁后静默换回原内容。锁着时只收点正文。

### 摘要、签消息和随机字节

清单用 `crypto/v1`，接口在 `fuyu_system_machine::crypto`。小段数据用 `Input::Bytes`，最多 1 MiB。文件用 `Input::Path`，大块数据用 `Input::Blob`。主程序分段读，计算时不要改文件。

```rust
use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_machine::crypto::{Crypto, Hmac, Input};

async fn example(crypto: &dyn Crypto) -> Result<(), Failure> {
    let digest = crypto.hash(Caller::default(), Input::Path("map.bin".into())).await?;
    let key = crypto.make_secret(Caller::default(), ()).await?;
    let ask = Hmac { key, data: Input::Bytes(digest) };
    let tag = crypto.hmac(Caller::default(), ask).await;
    crypto.forget(Caller::default(), vec![key]).await?;
    let _tag = tag?;
    let _nonce = crypto.random(Caller::default(), 16).await?;
    Ok(())
}
```

`hash` 用 SHA-256，`hmac` 用 HMAC-SHA-256，都返回 32 字节。签消息单独用一把密钥，只传编号。`random` 每次取 1 到 65536 字节。测试用 `FakeCrypto`，可预填 `all().files` 和 `all().blobs`。假实现的结果只适合测流程，不能用于真实签名或校验。

### SQLite `DbV1`

| 方法 | 参数 | 返回 |
|---|---|---|
| `open` | `Open { path: String, read_only: bool, reset_if_damaged: bool }`：`path` 相对数据目录、绝对路径或 `:memory:`；开别的程序的库时设 `read_only` | `Opened { db: u64, set_aside: Option<String> }` |
| `execute` | `Execute { db, statement: Statement { sql: String, params: Vec<Value> } }` | `Changes { changes: u64, last_insert_rowid: i64 }` |
| `transaction` | `Transaction { db, statements: Vec<Statement> }`：全成或全不成 | `Vec<Changes>` |
| `query` | `Query { db, statement, page_rows: u32 }`：每段行数，0 是 200，最多 2000 | 分段的 `Page { columns: Vec<String>, rows: Vec<Vec<Value>> }`，像联网那样用 `collect` 收 |
| `close` | `Close { db }` | `()` |

只读打开别的程序的库，不会在它旁边建 `-wal` 或 `-shm`。一个 WAL 模式的库没人开着时，按不变的文件读，文件变了会自动重开。对方刚开始写的那一刻查询可能出错或少行，再查一次。有 `-wal` 内容却没有 `-shm` 的库打不开。

`Value` 是 `Null`、`Integer(i64)`、`Real(f64)`、`Text(String)`、`Blob(Vec<u8>)`。最多同时开 16 个库。订阅 `changed()`，订阅参数 `Watch { db }`，来的是 `Changed { db, tables: Vec<TableChange> }`，`TableChange { table: String, rows: Vec<i64>, truncated: bool }`。

```rust
async fn titles(db: Arc<dyn Db>) -> Result<Vec<String>, Failure> {
    let open = Open { path: "notes.db".into(), ..Open::default() };
    let handle = db.open(Caller::default(), open).await?.db;
    let statement = Statement { sql: "SELECT title FROM notes WHERE day = ?".into(), params: vec![Value::Integer(1)] };
    let (out, heard) = collect::<Page>();
    db.query(Caller::default(), Query { db: handle, statement, page_rows: 0 }, out).await?;
    let rows = heard.take()?.into_iter().flat_map(|page| page.rows);
    Ok(rows.filter_map(|row| match row.into_iter().next() {
        Some(Value::Text(title)) => Some(title),
        _ => None,
    }).collect())
}
```

### 从上次的位置读大日志 `ScanV1::stream_lines`

`lines` 只看每个文件开头，最多 4 MiB。要读完整个文件、下次只读新增的部分，用 `stream_lines`。Windows 和 macOS 都支持。

| 参数 `StreamLines` | 含义 |
|---|---|
| `files`、`rules` | 同 `lines`。最多 1000 个文件 |
| `offsets` | 每个文件从第几字节开始，键是 `files` 里的原样写法；没写的从头读。把上次最后一段的 `offsets` 原样传回 |
| `per_file` | 每个文件最多给几条，0 是不限。大文件建议给个数，下次接着读 |
| `zstd` | 解开 `.zst`（看扩展名或文件开头）。偏移按解开后的字节算 |
| `unfinished` | 连没有换行的最后一行也给。还在写的日志不要开 |

最后一段带 `offsets`、`restarted`（文件变短、已从头重读的序号，之前攒的数要丢掉）和 `more`（时间到了，拿着 `offsets` 再调一次）。调用中途失败或取消时，这次收到的行都丢掉，仍用原来的 `offsets`。读不了的文件在 `unread` 里，它的偏移停在读到的地方。被换成更长文件的情况认不出来。压缩文件每次续读都要从头解压。

```rust
async fn added(scan: Arc<dyn Scan>, offsets: BTreeMap<String, u64>) -> Result<Vec<StreamLinesPage>, Failure> {
    let request = StreamLines::new()
        .with_files(vec!["/logs/agent.jsonl".into()])
        .with_offsets(offsets)
        .with_zstd(true);
    let (out, heard) = collect::<StreamLinesPage>();
    scan.stream_lines(Caller::default(), request, out).await?;
    Ok(heard.take()?)
}
```

### 简繁转换 `TextV1`

清单写 `text/v1`，引 `fuyu-system-data`。`simplify` 繁转简，`to_traditional` 简转繁，都是一次最多 500 段（`MAX_TEXTS`，超限回 `bad-params`），整段转换、条数顺序和每段字数不变。按 OpenCC 常用词组转（如 `头发`→`頭髮`、`发现`→`發現`、`干净`→`乾淨`、`干活`→`幹活`），含日文假名的整行原样保留。Windows 和 macOS 结果一致；旧版主程序不支持 `to_traditional` 时回 `unsupported` 或 `no-method`。测试用 `FakeText::answer_to_traditional` 与 `asked_to_traditional()`。

```rust
use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_data::text::{Text, TextV1, Texts};

async fn convert(text: Arc<dyn Text>, lines: Vec<String>) -> Result<Vec<String>, Failure> {
    text.to_traditional(Caller::default(), Texts::new(lines)).await
}
```

### 音量和声音 `AudioV1`

直接播放时可以在 `Play` 上连用 `.with_volume(0.35).with_fade_in_ms(20_000).with_looping(true)`。渐强从这次播放的第一帧开始，停止后结束。

| 方法 | 参数 | 返回 |
|---|---|---|
| `play` | 用 `Play::new(id, path)`。路径写正斜杠的完整路径，也可用 `chime::own(…)` 选内置提示音。`volume` 取 0 到 1，`fade_in_ms` 默认 0，`looping` 默认关闭。同一个 `id` 再放会替换上一声 | `()` |
| `stop` | `Stop { id: String }` | `()` |
| `volume` | `()` | `Volume { level: f32, muted: bool }` |
| `set_volume` | `SetVolume { level: f32, from: Option<f32> }`：`from` 只在拖滑条时填拖之前的值，平时 `None` | `()` |
| `mute` | `Mute { muted: bool }` | `()` |
| `outputs` | `()` | `Vec<Output>`：`Output { id: String, name: String, kind: OutputKind, is_default: bool }`，当前默认输出排在最前 |
| `set_output` | `SetOutput { id: String }`：填 `Output.id`，必须由用户点击等直接动作发起（`Caller::by_user`） | `()` |

订阅 `volume()`，来 `Volume`；订阅 `outputs()`，连接时先送一次当前列表，之后插拔设备、改名或系统设置里切了默认输出都会再送一份 `Vec<Output>`。最多同时放 8 个，单个文件 32 MiB。

Windows N / KN 版没装「媒体功能包」时，只能放 PCM 的 WAV（浮屿自带提示音就是这种）；放 mp3 这类别的格式，`play` 返回 `unsupported`。要在所有机器上都响，音频文件用 16 位 PCM 的 WAV。

#### 列出和切换输出设备

`OutputKind` 有 `Speaker`、`Headphones`、`Headset`、`Bluetooth`、`Monitor`、`Usb`、`Other`（未知新枚举自动落回 `Other`），方便插件选图标。Windows 和 macOS 都支持列举、监听设备变化与切换默认输出（Windows 走 WASAPI 与 `IPolicyConfig`，macOS 走 CoreAudio 默认输出属性）；若系统拒绝改默认设备或调用不是用户点击触发（`!caller.by_user`），返回 `unsupported`；设备已拔掉或 `id` 不存在返回 `not-found`；空 `id` 返回 `bad-params`。没人订阅 `outputs()` 时主程序不留监听线程。

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_sound::audio::{AudioV1, Output, SetOutput};

let watch = cx.watch(AudioV1::outputs(), (), Act::Outputs);

let audio = cx.service::<AudioV1>();
cx.run(async move {
    audio.set_output(Caller::default(), SetOutput::new(chosen_id)).await
}, Act::Switched);
```

测试里用 `FakeAudio::set_outputs(vec![…])` 预置列表、用 `fake.emit(AudioV1::outputs(), &list)` 模拟插拔或外部切换；若通过 `fuyu_plugin::fake::Fake` 的 `host.click(…)` 测按钮切设备，用 `FakeAudio::for_clicks()` 构造假服务，再用 `audio.default_output()` 断言切到了哪个 `id`。

到点响铃交给到点单（`timer/v1` 的 `Notice.sound` 直接填 `chime::COMPLETE` 等名字，不用 `own`）；插件自己放一声浮屿自带的提示音（例如待办勾掉时「叮」一声），用 `audio.play` 配 `chime::own(COMPLETE)`。十个自带提示音常量都在 `fuyu_system_sound::audio::chime` 里（`ACK`、`APPROVAL`、`COMPACT`、`COMPLETE`、`ERROR`、`IDLE`、`QUESTION`、`QUOTA_LOW`、`QUOTA_RESET`、`START`）：

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_sound::audio::{
    AudioV1, Play,
    chime::{COMPLETE, own},
};

let audio = cx.service::<AudioV1>();
cx.send(async move {
    audio
        .play(
            Caller::default(),
            Play { id: "done".into(), path: own(COMPLETE), volume: 1.0, looping: false },
        )
        .await
});
```

要放插件自己的音频文件，插件读不到自己包里的 `assets/` 路径：用 `include_bytes!` 编进来，写进数据目录，再传 `format!("{}/ding.wav", cx.data_dir())`。

### 录麦克风声音 `AudioRecordV1`

从系统默认麦克风录一段 16 kHz 单声道 16 位 PCM WAV，音频数据全程流式写到主程序临时文件并通过 `blob/v1` 返回句柄，不进插件内存。默认最长 5 分钟（`DEFAULT_MAX_SECONDS = 300`），可设 1 到 `MAX_SECONDS`（1800 秒）；每个插件同时最多录 1 路（`MAX_RECORDINGS = 1`）。Windows 走 WASAPI，macOS 走 `AVAudioEngine`（macOS 15.0+）。

| 方法 | 参数 | 返回 |
|---|---|---|
| `start` | `Start::new()`（可选 `.with_max_seconds(Some(60))`） | `Started { id: u64, sample_rate: u32, channels: u16, max_seconds: u32 }` |
| `stop` | `Stop::new(id)` | `Recorded { id, blob, size, duration_ms, sample_rate, channels, reason }` |
| `cancel` | `Cancel::new(id)`：停录并丢弃临时音频，不生成 blob | `bool`（是否存在对应会话） |

订阅 `level()` 持续收 `Option<Level>`（`level` 和 `peak` 范围 0 到 1，`elapsed_ms` 为已录毫秒数；未录音或结束后回 `None`）；订阅 `ended()` 收自动收尾通知 `Ended { id, reason, recorded, error }`（达到最长时长 `MaxDuration`、电脑睡眠 `Sleep`、默认麦克风断开无法重连 `DeviceLost` 或采集失败 `Failed` 时触发）。录音中途换默认麦克风会尝试切到新设备继续录，切不过去或电脑睡眠时自动把已录内容封好 WAV；插件停用时立刻关麦、停线程并丢弃临时音频，没人录音时不留后台线程。

常见错误码：系统没给麦克风权限回 `os-permission`（`failure.permission.as_deref() == Some("microphone")`），无可用麦克风回 `not-found`，已在录音回 `busy`，时长越界回 `bad-params`，当前平台不支持回 `unsupported`。收到 `os-permission` 时，可在用户操作后通过 `os-permission/v1` 查 `"microphone"`（`MICROPHONE`）状态，或调 `open_settings` 打开系统设置的麦克风隐私页。拿到 `recorded.blob` 后用 `BlobV1` 读取、另存或转借，用完记得 `release`。

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{BlobV1, Id};
use fuyu_system_sound::record::{AudioRecordV1, Start, Stop};

let _levels = cx.watch(AudioRecordV1::level(), (), Act::Level);
let _ended = cx.watch(AudioRecordV1::ended(), (), Act::Ended);

let record = cx.service::<AudioRecordV1>();
cx.run(async move {
    record.start(Caller::default(), Start::new()).await
}, Act::Started);

let record = cx.service::<AudioRecordV1>();
cx.run(async move {
    record.stop(Caller::default(), Stop::new(session_id)).await
}, Act::Stopped);

let blobs = cx.service::<BlobV1>();
cx.send(async move {
    let _ = blobs.release(Caller::default(), Id::new(recorded.blob)).await;
});
```

测试里用 `FakeAudioRecord`：`set_unsupported(true)` 测不支持，`set_permission_denied(true)` 测无权限，`set_recorded(blob, size, duration_ms)` 预设返回值，`finish(id, StopReason::Sleep)` 生成 `Ended` 配 `fake.emit(AudioRecordV1::ended(), &ended)`。

### 显示器、亮度、截图 `ScreenV1`

| 方法 | 参数 | 返回 |
|---|---|---|
| `displays` | `()` | `Displays { displays: Vec<Display> }`，`Display { id: String, bounds: Rect, work_area: Rect, scale: f32, primary: bool }` |
| `brightness` | `()` | `Brightness { level: f32, settable: bool }` |
| `set_brightness` | `SetBrightness { level: f32 }`：0 到 1 | `()` |
| `capture` | `Capture { source: Source, to: Option<String> }`：`Source::Display(id)`、`Region(Rect)`、`Window(id)`；现在**一定要给 `to`**（存 PNG 的完整路径，正斜杠，文件夹要已存在） | `Captured { area: Rect, blob: Option<u64>, path: Option<String> }` |
| `pixel` | `Point { x: i32, y: i32 }` | `Color { r: u8, g: u8, b: u8 }` |
| `targets` | `ReadTargets { controls: bool }` | `Targets { windows: Vec<Target> }`，`Target { window: String, bounds: Rect, parts: Vec<Rect> }` |

`Rect { x: i32, y: i32, width: i32, height: i32 }`，物理像素。订阅 `displays()` 来 `Displays`；`brightness()` 来 `BrightnessState { now: Option<Brightness>, problem: Option<String> }`。这里的 `Point` 和界面的 `fuyu_plugin::Point` 重名。

### 单个窗口和识别语言

- **只截一个窗口**：`capture` 传 `Source::Window(id)` 就不带遮挡。声明了不许被截屏的窗口报 `failed`，不会给黑图；Mac 没给录屏权限报 `os-permission`。
- **窗口阴影**：`Capture::new(Source::Window(id)).with_window_shadow(true)`，只有 macOS 支持，Windows 报 `unsupported`。图比 `area` 大出阴影那一圈，`area` 仍是窗口本身。
- **框选时点单个窗口**：`ScreenPickV1::open` 传 `Open::new().with_isolate_window(true)`。用户点中一个窗口、没画任何东西时，单独抓那个窗口（抓的是点下去那一刻），回来的 `Shot.isolated` 是 `true`。画过东西、抓不到、窗口跨出屏幕时仍给冻结画面上裁的图，`isolated` 是 `false`。
- **装了哪些识别语言**：`ocr/v1` 的 `languages` 返回 `Languages { installed: Vec<String>, addable: bool }`。`installed` 为空时 `recognize` 报 `unsupported`。`addable` 为真（只有 Windows）时可以调 `open_language_settings` 打开系统的语言设置；macOS 的识别语言是系统自带的，调它报 `unsupported`。测试里用 `FakeOcr::set_languages`、`opened_settings()`。
- **小键盘数字**：Windows 上带 `Shift` 的数字快捷键（如 `Ctrl+Shift+1`）按小键盘的数字也会触发。

### 录屏 `ScreenRecordV1`

把一块屏幕区域或单个窗口录成 H.264 MP4（可选带 AAC 系统声音），画面和音频全程在主程序内编码并按分片 MP4（fMP4）持续刷盘，不进插件内存。每个插件同时最多录 1 路（`MAX_RECORDINGS = 1`），帧率 1 到 60（默认 `DEFAULT_FPS = 30`），最长有效时长默认 10 分钟（`DEFAULT_MAX_SECONDS = 600`）、可设 1 到 `MAX_SECONDS`（1800 秒），输出最长边上限 `MAX_SIDE`（4096，超出按比例缩成偶数），单文件上限 `MAX_BYTES`（480 MiB，留足单插件 `blob/v1` 512 MiB 配额余量）。Windows 走 WGC + Media Foundation，macOS 走 `SCStream` + `AVAssetWriter`（macOS 15.0+）；主程序异常退出时，磁盘上已刷出的分片仍可直接打开播放。

| 方法 | 参数 | 返回 |
|---|---|---|
| `start` | `Start::new(Target::Region(rect))` 或 `Target::Window(id)`（可选 `.with_fps(Some(30))`、`.with_system_audio(true)`、`.with_max_seconds(Some(300))`） | `Started { id, width, height, fps, system_audio, max_seconds }` |
| `pause` | `Pause::new(id, true)` 暂停、`Pause::new(id, false)` 继续 | `Progress { id, elapsed_ms, paused }` |
| `stop` | `Stop::new(id)`：封尾并转入 `blob/v1` | `Recorded { id, blob, size, duration_ms, width, height, system_audio, reason }` |
| `cancel` | `Cancel::new(id)`：停录并删掉临时 MP4，不建 blob | `bool` |
| `status` | `()` | `Option<Progress>` |

订阅 `progress()` 收 `Option<Progress>`（`elapsed_ms` 扣除暂停区间，空闲时为 `None`）；订阅 `ended()` 收自动收尾 `Ended { id, reason, recorded, error }`（`MaxDuration`、`MaxSize`、`DiskFull`、`Sleep`、`TargetLost`、`Failed`）。macOS 缺录屏权限回 `os-permission`（`permission == Some("screen-recording")`），系统不支持录屏或开了 `system_audio` 但系统不支持录系统声音回 `unsupported`，已在录回 `busy`。拿到 `recorded.blob` 后用 `BlobV1` 另存并释放：

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{BlobV1, Save, with_owned};
use fuyu_system_capture::{
    record::{Pause, ScreenRecordV1, Start, Stop, Target},
    screen::Rect,
};

let _progress = cx.watch(ScreenRecordV1::progress(), (), Act::Progress);
let _ended = cx.watch(ScreenRecordV1::ended(), (), Act::Ended);

let rec = cx.service::<ScreenRecordV1>();
let req = Start::new(Target::Region(Rect::new(0, 0, 1280, 720))).with_system_audio(true);
cx.run(async move { rec.start(Caller::default(), req).await }, Act::Started);

let rec = cx.service::<ScreenRecordV1>();
cx.run(async move { rec.pause(Caller::default(), Pause::new(id, true)).await }, Act::Paused);

let (rec, blobs) = (cx.service::<ScreenRecordV1>(), cx.service::<BlobV1>());
cx.run(
    async move {
        let done = rec.stop(Caller::default(), Stop::new(id)).await?;
        with_owned(&*blobs, [done.blob], async {
            blobs.save(Caller::default(), Save::new(done.blob, "clip.mp4".into())).await
        })
        .await
    },
    Act::Saved,
);
```

测试里用 `FakeScreenRecord`：`set_unsupported(true)`、`set_system_audio_unsupported(true)`、`set_permission_denied(true)`、`advance(id, ms)`、`finish(id, StopReason::Sleep)`。

### 摄像头麦克风、大写键 `DeviceV1`

| 方法 | 参数 | 返回 |
|---|---|---|
| `in_use` | `()` | `InUse { camera: Vec<String>, microphone: Vec<String> }`：占用它的程序 |
| `caps_lock`、`num_lock` | `()` | `LockState { on: bool, cause: Option<Cause> }`，`Cause` 是 `Key` 或 `Wake`；Mac 上 `num_lock` 总是关 |
| `set_caps_lock` | `SetLock { on: bool }` | `()` |

订阅 `in_use()`、`caps_lock()`、`num_lock()`，来的类型同上。

#### 蓝牙耳机、键鼠的电量

`peripherals(())` 返回连着的蓝牙设备 `Vec<Peripheral>`，按名字排。订阅 `peripherals()` 在设备连上、断开或电量变了时再来一次。只在有人订阅时才查，Windows 约 10 秒一次，macOS 约 30 秒一次，所以会晚一点。清单的 `uses` 里加 `"device/v1"`。

| 字段 | 内容 |
|---|---|
| `id` | 浮屿没退出时同一台设备不变，用它分辨设备；和设备本身无关。地址和序列号不给 |
| `name` | 系统里的名字，可能是空串 |
| `kind` | `Headphones`、`Speaker`、`Keyboard`、`Mouse`、`Trackpad`、`Gamepad`、`Other` |
| `percent` | `Option<u8>`，0 到 100。系统读不到就是 `None`，不要当成 0 |
| `left_percent`、`right_percent`、`case_percent` | 耳机左右和充电盒。只有 macOS 分得出 |

只看蓝牙设备。用自家接收器（如罗技的 USB 接收器）连的键鼠、手柄的 XInput 电量格数都不在里面。Windows 上有些经典蓝牙设备不上报电量。低电提醒和“连上了”的提示要自己比前后两次。

```rust
let watch = cx.watch(DeviceV1::peripherals(), (), Act::Peripherals);
```

测试里 `FakeDevice::set_peripherals(vec![Peripheral::new().with_id("p1".into()).with_percent(Some(15))])` 管 `peripherals` 的答复；订阅的新值用假主程序的 `emit` 推。

### 一直开着的程序 `ProcessV1`

跑完就给结果的用 `run`。要一直开着的（隧道、监听、长连接脚本）用下面几样：

| 方法 | 参数 | 返回 |
|---|---|---|
| `keep` | `Keep { id, program, args, cwd, env, env_remove, input, keep_stdin, output_mode }`：`id` 是你自己起的名字；`input` 可以不填，填了就在启动后写进标准输入，最长 1 MB，不留底、不进日志；`keep_stdin` 默认 `false`，写完就关掉标准输入，设 `true` 就一直开着；`output_mode` 默认 `OutputMode::Lines`，设 `OutputMode::Chunks` 按原始字节块回传 | `Kept { id, pid, run, started_ms, ended }`。同名、同命令的已经开着就直接给那一个；命令不同先停旧的。填了 `input` 而同名的还在跑，回 `busy`，不动正在跑的 |
| `write_stdin` | `WriteStdin { id, run, data }`：往开了 `keep_stdin` 的程序写字节，单次最多 1 MB；写 UTF-8 文本用 `WriteStdin::text(id, "…\n")`；填 `run` 能防止写进同名重开的新进程 | `()`，写进去了才回来，多次调用按先后写。名字或 `run` 不对回 `not-found`，没开 `keep_stdin` 或超长回 `bad-params`，程序已退或输入已关回 `gone`，排队超过 16 个回 `busy` |
| `close_stdin` | `KeptId { id }`：排在前面的写完后关掉标准输入，对方读到 EOF，程序继续跑；已经关了也算成功 | `()`。没有这个名字回 `not-found` |
| `kept` | `()` | `Vec<Kept>`：你开着的，和自己退出了还没放手的 |
| `let_go` | `KeptId { id }` | `bool`：连它起的程序一起停掉，停完才返回；没有这个名字是 `false` |
| `lines` | `Follow { id, run, after }` | `Vec<Said>`：`after` 之后还记着的行或字节块，最多 500 条 |

订阅 `said()`，参数也是 `Follow`，来的是 `Said { seq, line, bytes, error, ended }`。`Lines` 下一行一次，内容在 `line`（不带换行）；`Chunks` 下不等换行、不转码，读到的原始字节在 `bytes`（`Option<Bytes>`，一块最多 8 KB，`line` 是空串）。最后一条 `ended` 有值：`Ended { code, truncated }`，`truncated` 为 `true` 是结尾没收全，要告诉用户。`seq` 一个不漏地加一，跳了几个就是中间少了几条（插件太久没来取，或者 `lines` 记不下了：最多 500 行、合计 256 KB）。插件重启不影响程序：`start` 里用同样的 `Keep` 再调一次 `keep`，拿到的还是那一个，开着的标准输入也还在（用 `close_stdin` 关过的不会重开，要先 `let_go`）；再用 `lines` 从 `after: 0` 取旧行，最后拿最后一行的 `seq` 去订阅 `said`。直接从 `after: 0` 重新订阅，只会接着上次收到的往下送，补不到旧行。停用插件、浮屿退出或崩溃，程序都会结束。

对方一直不读输入时，`write_stdin` 按默认时限超时，排进去的数据仍在队里，要放弃就 `let_go`。测试用 `FakeProcess::stdin_writes(id)` 和 `stdin_closed(id)` 核对写了什么、关没关。

`info(Pid::new(pid))` 给出的命令行参数里，令牌、密钥、密码和网址里的登录口令会遮成 `***`，`--csrf_token` 这类令牌也遮。名字像、其实不是的保留原值：`--max-tokens 4096` 这类纯数字的上限，`--key-file /路径`，`--hotkey`、`--keymap`。

### 睡眠、锁屏、键鼠空闲和电源 `PowerV1`

`is_locked(())` 返回 `Locked { locked: bool }`。订阅 `sleep()`、`wake()`、`lock()`、`unlock()`，来的是 `()`，动作变体写成 `Act::Woke` 时订阅写 `cx.watch(PowerV1::wake(), (), |()| Act::Woke)`。

`idle(())` 返回键鼠已有多久没动：`Idle { seconds: u32, millis: u64 }`，只给时长，不给任何按键或鼠标内容。订阅 `PowerV1::idle()` 传 `IdleAfter::new(秒数)`（至少 `1` 秒，`0` 回 `bad-params`），来的是 `IdleState { idle: bool }`：先给当前是否已满阈值，之后只在跨过阈值和重新有输入时各发一次。无人订阅时不轮询、不留线程或钩子。Windows 和 macOS 都支持；没有交互桌面的会话回 `unsupported`。

`lock_screen(())`、`sleep(())`、`display_off(())` 分别锁屏、让电脑睡眠、只关屏幕（不锁屏不睡眠）。三项都只能由用户刚点的按钮或命令触发（10 秒内的 `by_user`），后台定时或订阅里调用回 `unsupported`。Windows 和 macOS 都支持；机器不支持睡眠或会话无桌面时回 `unsupported`。

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_machine::power::{IdleAfter, Power, PowerV1};

let watch = cx.watch(PowerV1::idle(), IdleAfter::new(300), |s| Act::Away(s.idle));

let power = cx.client::<PowerV1>();
cx.send(async move { power.lock_screen(Caller::default(), ()).await });
```

`source(())` 返回 `Source { battery: bool }`，订阅 `source()` 在插拔电源时再来一次。

不让电脑睡：订阅 `awake()`，参数 `KeepAwake { display: bool, reason: String }`，来的是 `Awake { held, since_ms, problem }`。订着就是拿着，取消订阅就放开。插件停用、卸载、一直起不来，或者浮屿退出、崩溃，都会放开；插件只是重启时会留着，`start` 里要用同样的参数再订一次。

测试用 `FakePower`：`set_idle_seconds` / `set_idle_millis` 设空闲读数，`set_idle_unsupported(true)` 模拟不支持；挂在 `fuyu_plugin::fake::Fake` 上测点击锁屏、睡眠、关屏时用 `FakePower::for_clicks()`，用 `actions()` 核对执行过的 `PowerAction`；模拟阈值状态用 `fake.emit_for(PowerV1::idle(), IdleAfter::new(300), &IdleState::new(true))`。

### 处理器、内存、显卡、网速 `SysinfoV1`

| 方法 | 参数 | 返回 |
|---|---|---|
| `base` | `BaseRequest { memory, network, cpu_temperature }`：要哪几样费事的 | `BaseReading`：总占用、每核占用、型号、内存、开机多久、电脑名、网速、处理器温度 |
| `gpu` | `GpuRequest { detail, memory }` | `GpuSource`：Windows 填 `adapters`（每张卡的各引擎）和 `nvidia`，Mac 填 `shared`；`pending` 时过一秒再问 |
| `top_programs` | `TopProgramsRequest { limit }` | `Vec<ProgramUse>`：最占处理器的和最占内存的各 `limit` 个，合在一起、不重复、不排序；一个程序的多个进程合成一行 |
| `disk`、`battery` | `()` | 系统盘 `Option<DiskInfo>`、电池 `Option<BatteryInfo>`，没有就是 `None` |

`BatteryInfo` 有 `percent`、`charging`、`plugged_in`，以及下面四项。系统不知道就是 `None`，刚插拔电源时常常如此。

| 字段 | 内容 |
|---|---|
| `remaining_minutes` | 还能用几分钟。接着电源时为 `None` |
| `time_to_full_minutes` | 几分钟充满。没在充时为 `None`。Windows 上是按还差的电量和当前功率算的 |
| `rate_mw` | 进电池的功率，毫瓦，放电时是负数 |
| `health_percent` | 现在最多能装的电量占出厂时的百分比 |

在 `[package.metadata.fuyu]` 的 `uses` 里加 `"sysinfo/v1"`。在 `[dependencies]` 里加 `fuyu-system-machine = { path = "<sdk>/system/machine" }`，把 `<sdk>` 换成开发包路径。表里的请求也有 `#[non_exhaustive]`。包外这样构造，`let` 放在函数里。

```rust
use fuyu_system_machine::sysinfo::{BaseRequest, GpuRequest, TopProgramsRequest};

let base = BaseRequest::new().with_memory(true).with_network(true).with_cpu_temperature(false);
let gpu = GpuRequest::new().with_detail(true).with_memory(true);
let top = TopProgramsRequest::new(5);
```

`BaseRequest::new()` 的三个开关默认都关。没人问就不采样。拿到 `BaseReading` 后这样读。

| 字段 | 单位和缺值 |
|---|---|
| `cpu_percent`、`cores` | 总占用和各核占用，0 到 100。各插件共用采样，通常比较前后两次计数。当前实现首次或间隔达到 60 秒时会采约 200 毫秒。400 毫秒内再问可复用读数 |
| `memory_used_bytes`、`memory_total_bytes` | 已用是 `Option<u64>`，没要时为 `None`。总量是 `u64`。都是字节，除以 1,048,576 得 MiB。算比例前先确认总量大于 0 |
| `network` | `Option<NetworkRate>`。没要或没有可比计数时为 `None`。首次或旧样本过期时先记计数，下次再算。`down_bytes_per_sec` 是接收，`up_bytes_per_sec` 是发送，都是 `u64` 字节/秒，不用再除以间隔 |
| `cpu_temperature` | 没要时为 `None`。要了也要分别看 `sensor_c`（处理器传感器）和 `zone_c`（主板热区），两项都是 `Option<f64>`，单位 °C。Mac 两项都为空 |

#### 窗口可见时每秒读一次

沿用[选屏示例的清单](examples/taskbar-screen/rust/Cargo.toml)和[文案](examples/taskbar-screen/rust/text/)。接入点只取岛页 `main` 和窗口 `strip`，保留 `display` 设置。下面是简化的 `src/lib.rs`。用户点开窗口后，上行显示已用内存，下行显示下载速度。

保留 `fuyu-plugin`、`serde` 和 `fuyu-contracts-island`，加上第 8 节的 `fuyu-system-base` 和上面的 `fuyu-system-machine`。本例用 `uses = ["island/v1", "timer/v1", "sysinfo/v1"]`。保留列屏按钮时再加 `"screen/v1"`。

```rust
use fuyu_contracts_island::{IslandV1, OpenWindow};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts, Watch, api::Caller};
use fuyu_plugin::view::{Size, button, column, text};
use fuyu_system_base::timer::{Cancel, Every, TimerV1};
use fuyu_system_machine::sysinfo::{BaseReading, BaseRequest, SysinfoV1};
use serde::{Deserialize, Serialize};

const ID: &str = "strip.sample";
fn target() -> Surface { Surface::new(Point::Window, "strip") }

#[derive(Default, Serialize, Deserialize)]
pub struct Meter {
    #[serde(skip)]
    live: Live,
}

#[derive(Default)]
struct Live {
    screen: Option<Watch>,
    due: Option<Watch>,
    armed: bool,
    switching: bool,
    busy: bool,
    round: u64,
    value: Option<BaseReading>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Open,
    #[serde(skip)] Awake(bool),
    #[serde(skip)] Tick,
    #[serde(skip)] Timer(bool, Result<(), Failure>),
    #[serde(skip)] Read(u64, Option<BaseReading>),
}

impl Live {
    fn set(&mut self, on: bool, cx: &mut Cx<Act>) {
        if on != self.due.is_some() {
            self.round += 1;
            self.value = None;
            if on {
                self.due = Some(cx.watch_some(TimerV1::due(), (), |d| (d.id == ID).then_some(Act::Tick)));
            } else if let Some(w) = self.due.take() {
                cx.unwatch(w);
            }
        }
        if self.switching || self.armed == on { return; }
        self.switching = true;
        let timer = cx.service::<TimerV1>();
        cx.run(async move {
            if on {
                timer.every(Caller::default(), Every::new(ID.into(), 1_000)).await
            } else {
                timer.cancel(Caller::default(), Cancel::new(ID.into())).await.map(|_| ())
            }
        }, move |result| Act::Timer(on, result));
    }
}

impl Plugin for Meter {
    type Act = Act;
    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml"),
    };

    fn visible(&mut self, s: &Surface, shown: bool, cx: &mut Cx<Act>) {
        let m = &mut self.live;
        if s != &target() || shown == m.screen.is_some() { return; }
        if shown {
            m.screen = Some(cx.watch(SysinfoV1::displays_awake(), (), |d| Act::Awake(d.awake)));
        } else if let Some(w) = m.screen.take() {
            cx.unwatch(w);
            m.set(false, cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let m = &mut self.live;
        match act {
            Act::Open => {
                let island = cx.service::<IslandV1>();
                let open = OpenWindow::new(target().id);
                cx.send(async move { island.open_window(Caller::default(), open).await });
            }
            Act::Awake(on) => m.set(on && cx.is_visible(&target()), cx),
            Act::Timer(on, result) => {
                m.switching = false;
                m.armed = on && result.is_ok();
                if let Err(e) = result { eprintln!("{e}"); }
                if on != m.due.is_some() { m.set(!on, cx); }
            }
            Act::Tick => {
                if m.due.is_none() || !cx.is_visible(&target()) { return; }
                cx.redraw(&target());
                if m.busy || !m.armed || m.switching { return; }
                m.busy = true;
                let round = m.round;
                let sys = cx.service::<SysinfoV1>();
                let req = BaseRequest::new().with_memory(true).with_network(true);
                cx.run(async move { sys.base(Caller::default(), req).await }, move |r| Act::Read(round, r.ok()));
            }
            Act::Read(round, value) => {
                m.busy = false;
                if round == m.round && m.due.is_some() && cx.is_visible(&target()) {
                    m.value = value;
                    cx.redraw(&target());
                }
            }
        }
    }

    fn view(&self, s: &Surface, env: &Env) -> Node {
        if s != &target() { return button(env.t("open")).on(Act::Open).into(); }
        let r = self.live.value.as_ref();
        let ram = r.and_then(|v| v.memory_used_bytes).map(|n| format!("{} MiB", n / 1_048_576));
        let down = r.and_then(|v| v.network).map(|n| format!("{} B/s", n.down_bytes_per_sec));
        let line = |label: &str, v: Option<String>| text(format!("{label} {}", v.as_deref().unwrap_or("—"))).size(Size::Xs);
        column([line("RAM", ram), line("↓", down)]).gap(Size::None).into()
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.visible(&target(), false, cx);
        if self.live.switching && !self.live.armed {
            let timer = cx.service::<TimerV1>();
            cx.send(async move { timer.cancel(Caller::default(), Cancel::new(ID.into())).await.map(|_| ()) });
        }
    }
}

fuyu_plugin::export!(Meter);
```

先订 `SysinfoV1::displays_awake()`。等 `DisplaysAwake` 的 `awake` 为 `true`，再订 `due`、开表。熄屏只留亮屏订阅，隐藏连它也退掉。`switching` 让登记和撤销排队，收到答复后再按当前需要开停。插件停止时若登记还没回，就直接发撤销请求。示例不自动重试失败的定时器调用。

`busy` 到读完才清，错过的秒不补。停表不会取消已发出的 `base`。重新显示或亮屏后，旧轮次的结果只能清掉 `busy`。读取失败或字段缺失显示 `—`，真实的 0 照常显示。

SDK 先更新可见性再调 `visible`。`act` 默认让所有可见页重画。到点和收到有效答复时用 `cx.redraw` 只刷目标窗。SDK 会比较序列化后的状态，变了才发存档。临时曲线也放在 `#[serde(skip)]` 的 `live` 里，限制点数。选屏、单位等用户偏好放清单设置。

- **选屏**。Windows 横向任务栏用 `window = "taskbar"`。`screen` 填 `primary`（默认）、`all`（每块带横向任务栏的屏幕各放一条）或 `screen/v1` 的显示器 id，`screen_setting` 指向优先读取的字符串设置。同一块屏的同一个位置才互斥，不同屏幕互不冲突。`all` 里拔掉的屏幕收起，插回来再出现；单独指定的屏幕断开时暂用主屏，不改设置，接回再回去。别传 `instance` 或 `at`。主动隐藏仍占位，关闭才释放。见[选屏、隐藏和关闭](examples/taskbar-screen/README.md)。
- **任务栏短时消失**。小条已经显示过，主程序会继续找位置。`visible` 收到 `false` 时停采，等再次可见再采。不要循环开窗。首次打开就没有横向任务栏、没找到任务栏或同屏被占，会分别报 `unsupported`、`not-found` 或 `busy`。
- **浮屿重启**。在清单里加 `auto_open = true` 可让浮屿启动且插件就绪时自动出现。用户手动关掉过的不会再自己回来，直到用户再次手动打开；仍应保留岛页按钮。主动重新显示需要用户操作。Mac 没有这种小条（报 `unsupported`），改用同 id 的[普通窗口](#自己的窗口)，或从[菜单栏项目](examples/menu-item/)打开弹窗。实际遮挡、恢复和两行能否放下都要在真机确认。

#### 多屏任务栏小条与启动自动出现

在 `Cargo.toml` 的 `plugin-window/v1` 里加 `screen`（`"primary"`、`"all"` 或 Windows `screen/v1` 显示器 id）和 `auto_open = true`：

```toml
[package.metadata.fuyu]
uses = ["island/v1"]
points = [
  { kind = "island.page/v2", id = "main", title = { zh = "示例", en = "Demo" } },
  { kind = "plugin-window/v1", id = "strip", window = "taskbar", width = 160, screen = "all", auto_open = true, title = { zh = "小条", en = "Strip" } },
]
```

最短的插件代码（Windows 开在每块屏上，macOS 收到 `unsupported` 并在岛页显示提示）：

```rust
use fuyu_contracts_island::{CloseWindow, IslandV1, OpenWindow};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{button, column, text};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub struct StripDemo {
    #[serde(skip)]
    error: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub enum Act { Open, Close, Done(Result<(), Failure>) }

impl Plugin for StripDemo {
    type Act = Act;
    const TEXT: Texts = Texts { zh: "open = \"打开小条\"\nclose = \"关闭小条\"\n", en: "open = \"Open strip\"\nclose = \"Close strip\"\n" };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.id == "strip" {
            return text(format!("{}×{}", env.frame().width, env.frame().height)).into();
        }
        let mut items = vec![
            Node::from(button(env.t("open")).on(Act::Open)),
            button(env.t("close")).on(Act::Close).into(),
        ];
        if let Some(code) = &self.error {
            items.push(text(code.clone()).into());
        }
        column(items).into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let island = cx.service::<IslandV1>();
        match act {
            Act::Open => cx.run(async move { island.open_window(Caller::default(), OpenWindow::new("strip".into())).await }, Act::Done),
            Act::Close => cx.run(async move { island.close_window(Caller::default(), CloseWindow::new("strip".into())).await }, Act::Done),
            Act::Done(result) => self.error = result.err().map(|e| e.code),
        }
    }
}

fuyu_plugin::export!(StripDemo);
```

测试里可用 `FakeIsland::declare_window("strip", WindowKind::Taskbar)` 与 `FakeIsland::without_taskbar()` 覆盖 Windows 成功和 macOS 返回 `unsupported`。

### U 盘和移动硬盘 `VolumesV1`

`external(())` 返回现在插着的 U 盘、存储卡和 USB 硬盘 `Vec<Volume>`（`root`、`label`、`file_system`、`serial`、`total_bytes`、`free_bytes`），不读盘上的文件，没插卡的读卡器不列。插上或拔掉时来 `changed()`（`()`），收到再列一次，不用定时去问；刚插上的盘可能要过一两秒才读得出名字和大小。

Mac 上一样用：`root` 是 `/Volumes/名字`（末尾没有斜杠），`serial` 是卷的 UUID，打开的磁盘映像（`.dmg`）和网络盘不列。

`eject(Eject::new(root))` 安全弹出一个盘，`root` 用 `external` 给的那个。返回成功就能拔了；同一个物理盘上的别的分区一起弹出。只在用户刚点过按钮或执行过命令时能用，要直接在那次动作里调，否则回 `unsupported`。

```rust
let volumes = cx.service::<VolumesV1>();
let root = volume.root.clone();
cx.run(async move { volumes.eject(Caller::default(), Eject::new(root)).await }, Act::Ejected);
```

| 错误 | 意思 |
|---|---|
| `busy` | 还有程序占着盘上的文件；Windows 的说明里尽量带上是谁 |
| `protected` | 系统所在的盘，或者不是外部盘 |
| `not-found` | 那里没有盘 |

Windows 上 U 盘和 USB 硬盘走“安全删除硬件”（读卡器会整个移除，重插才回来），机器自带的卡槽只弹出卡。Mac 上走“推出”。测试用 `FakeVolumes::for_clicks()` 把每次调用都当成用户点的，`ejected()` 看弹过哪些，`refuse_eject` 装一次失败。

### 复制和跨盘搬移文件

`FsV1` 的 `transfer` 复制一个文件或文件夹，带分段进度；`delete_source` 为真是搬移，可以跨盘（`rename` 跨盘搬不了文件夹）。

```rust
use fuyu_plugin::{Failure, api::Caller, each};
use fuyu_system_data::fs::{Fs, Transfer, TransferProgress};

async fn carry(fs: &dyn Fs, from: String, to: String) -> Result<(), Failure> {
    let (out, handled) = each(|p: TransferProgress| println!("{:?} {} / {}", p.phase, p.bytes, p.of_bytes));
    fs.transfer(Caller::default(), Transfer::new(from, to).with_delete_source(true), out).await?;
    handled.done()
}
```

- `to` 是新的完整名字，它的文件夹要先有。那里已经有东西就回 `bad-params`，从不覆盖。
- 跨盘时先拷到 `to` 旁边的 `.fuyu-*.part`，逐字节核对，再改名到位；搬移到这时才删原文件。失败或取消时原文件原样留着，半份副本删掉；断电可能留下 `.part`。
- 同一个盘上的搬移就是改名，只报一次 `done`。
- `phase` 依次是 `copying`、`checking`、`removing`、`done`，每换一步计数从零开始。进度大约一秒几次。
- 复制时原文件变了回 `busy`，什么也不动。删原文件时有删不掉的也回 `busy`：`to` 里是全的，说明里写着原处剩几项。
- 链接和快捷方式式的目录连接不复制：里面有就整个回 `bad-params`。一次最多 10 万个文件和文件夹；同时最多 4 个，多了回 `busy`；一次最长 4 小时。丢掉这个调用或停用插件就取消，进了 `removing` 会删完。
- 文件夹本身的时间和属性不带过去。Windows 带文件的时间、属性和备用数据流；Mac 带时间、权限和扩展属性。
- 测试用 `FakeFs`：内存里照样复制和搬移。

### 别的程序的窗口 `WindowsV1`

| 方法 | 参数 | 返回 |
|---|---|---|
| `list`、`front` | `()` | `Vec<Window>`、最前面的 `Option<Window>`。`bounds` 是看得见的边框，Windows 上是物理像素，Mac 上是点 |
| `focus` | `Focus { id }` | `()`：带到最前面 |
| `place` | `Place { id, bounds }` | `Bounds`：摆完真正落在哪。最小化、最大化的先还原，不抢焦点。浮屿自己的窗口回 `protected`，窗口没了回 `gone`，Mac 没有「辅助功能」权限回 `os-permission` |
| `set_state` | `SetState { id, state }` | `()`：`WindowState::Minimized`、`Maximized`、`Restored` |
| `covered` | `()` | 被全屏程序占满的屏 `Vec<Bounds>` |

订阅 `front()`、`covered()`，和 `flashed()`（任务栏闪了，只在 Windows）。

#### 最小化、最大化、还原

只在用户刚点过按钮或执行过命令时能用，要直接在那次动作里调；定时器、订阅回调里调回 `unsupported`。

```rust
let windows = cx.service::<WindowsV1>();
let ask = SetState::new(id, WindowState::Minimized);
cx.run(async move { windows.set_state(Caller::default(), ask).await }, Act::Turned);
```

- `Restored` 是回到平常大小：最小化、最大化都取消。
- 浮屿自己的窗口回 `protected`，窗口没了回 `gone`。程序不让改、窗口本来没有那个按钮回 `failed`。
- Mac 要「辅助功能」权限，没有回 `os-permission`。Mac 不支持 `Maximized`，回 `unsupported`。
- 测试用 `FakeWindows::for_clicks()` 把每次调用都当成用户点的，用 `states()` 看调过什么。`FakeWindows::default()` 只认 `by_user`。

### 前台程序和焦点控件 `AppsV1`、`AccessibilityV1`

| 方法 | 参数 | 返回 |
|---|---|---|
| `AppsV1::front` | `()` | `Option<App>`，`App { name: String, file: String, path: String, own: bool }`；`app.is_one_of(&[String])` 按名字认 |
| `AccessibilityV1::focused` | `()` | `Focused { kind: Kind, password: bool, own: bool }`，`Kind` 是 `Edit`、`Document`、`Button`、`List`、`Other`；没有焦点时失败 `not-found` |

订阅 `AppsV1::front()` 来 `Option<App>`，`AccessibilityV1::focused()` 来 `Option<Focused>`。

`AppsV1::installed(())` 返回装着的程序 `Vec<Installed>`，要一两秒，所以留着用，先订 `changed()` 再取，来了再取一次。按 `name` 和 `aliases` 找，记住和打开都用 `path`：`launch(Launch::new(path))`，图标拿它问 `image/v1` 的 `icon_of`。

### 带文件打开，唤起收进托盘的软件

这两样都只在用户刚点过按钮或执行过命令时能用，其余时候回 `unsupported`。

```rust
let apps = cx.service::<AppsV1>();
let open = Launch::new(program).with_files(vec![file]);
cx.run(async move { apps.launch(Caller::default(), open).await }, Act::Opened);

let apps = cx.service::<AppsV1>();
let show = Activate::new(program);
cx.run(async move { apps.activate(Caller::default(), show).await }, Act::Shown);
```

**带文件打开**。`files` 是完整路径，最多 64 个，合计不超过 16 KiB。相对路径回 `bad-params`，文件不在回 `not-found`。程序认不认这些文件由它自己定。`.url`、`.appref-ms` 快捷方式和指向非 `.exe` 的快捷方式不收文件，回 `unsupported`。商店应用只收它登记过的文件类型，别的回 `failed`；浮屿以管理员运行时回 `unsupported`。Mac 等同 `open -a 程序 文件…`。

**唤起**。`activate` 的 `path` 填 `App.path` 或 `Installed.path`。

- 程序有窗口，直接带到最前面。
- 只剩托盘图标（Mac 是菜单栏图标或没开窗口），按 `launch` 的办法再开一次，等它亮出窗口，最多 4 秒。只能开一个的程序会把原窗口亮出来；**能多开的程序会多开一个**。
- 没在运行回 `gone`，要开它就改用 `launch`。一直没亮出窗口回 `failed`。
- 认不出它的窗口回 `unsupported`，比如带启动参数的快捷方式（浏览器装的网页应用、有些自动更新的程序）。这时可以问用户，或直接 `launch`。
- 测试用 `FakeApps::for_clicks()`，`set_running(…)` 说哪些在运行，`activated()` 和 `launches()` 看调过什么。

### 查看一个程序的信息

把 `AppsV1` 返回的程序路径传给 `info`。这一步不会启动程序。

```rust
let apps = cx.service::<AppsV1>();
cx.run(async move { apps.info(Caller::default(), path).await }, Act::GotInfo);
```

`fuyu_system_desktop::apps::Info` 给出 `name`、`path`、`version` 和 `icon`。系统没提供版本时为空。图标是 PNG 的 blob 编号，取不到时为空，用完调 `BlobV1` 的 `release`。测试用 `FakeApps::set_info` 预填。

### 系统权限 `OsPermissionV1`

清单 `uses` 加 `"os-permission/v1"`，依赖 `fuyu-system-desktop`，类型在 `fuyu_system_desktop::permission`。只查询系统授权状态、绝不弹框；`state(About::new(name))` 返回 `State`（`Granted`、`Missing`、`NotNeeded`、`Unknown`），`open_settings(Page::new(name))` 打开系统设置对应页面（同一项 10 秒内只开一次，没有页面时回 `unsupported`），订阅 `changed()` 接收状态变化。

| 常量 | 名字 | 说明 |
|---|---|---|
| `ACCESSIBILITY` | `"accessibility"` | 辅助功能：自动粘贴、取选中文字、窗口操作等 |
| `SCREEN_RECORDING` | `"screen-recording"` | 屏幕录制：截图、录屏、框选翻译、取色（允许后需重开浮屿） |
| `AUTOMATION` | `"automation"` | 自动化：按目标程序授权，需传 `About::with_target` |
| `PASTEBOARD` | `"pasteboard"` | 从其他 App 粘贴（macOS 15.4+） |
| `NOTIFICATIONS` | `"notifications"` | 系统通知（Windows 和 Mac 均支持 `open_settings`） |
| `KEYCHAIN` | `"keychain"` | 钥匙串（无系统设置页，`open_settings` 回 `unsupported`） |
| `FILES_AND_FOLDERS` | `"files-and-folders"` | 文件与文件夹（桌面、下载、文稿） |
| `MICROPHONE` | `"microphone"` | 麦克风：录麦克风声音（`audio-record/v1`）；未授权或尚未询问算 `Missing` |

Windows 上各项 `state` 均返回 `NotNeeded`，仅 `notifications` 支持 `open_settings`。测试用 `FakeOsPermission`：未设置的项按 Windows 行为回答，用 `set(name, target, state)` 指定状态，`opened()` 查看打开过的页面。

### 选中的文字 `SelectionV1`

`get(())` 返回 `Selection`（见第 6 节，多一个 `Busy`：上一次还没取完）。

### 粘贴、向指定窗口粘贴和打断 `PasteV1`

清单 `uses` 加 `"paste/v1"`，依赖 `fuyu-system-input`，类型在 `fuyu_system_input::paste`。

| 方法 | 参数 | 返回 |
|---|---|---|
| `paste` | `Paste { enter: bool }`：把键盘交回刚才的窗口并发粘贴快捷键，可选再按回车 | `Pasted` |
| `target` | `()`：粘贴会落到的程序 | `Option<App>` |
| `paste_to` | `PasteTo { window: u64, text: String, submit: SubmitKey, preserve_clipboard: bool }`：聚焦指定窗口、写入并粘贴文本，可选按提交键并还原原剪贴板 | `Pasted` |
| `send_key` | `WindowKey { window: u64, key: Key }`：聚焦指定窗口并发送控制键（现支持 `Key::Escape`） | `Pasted` |

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_input::paste::{PasteTo, PasteV1, Pasting, SubmitKey, WindowKey};

let paste = cx.client::<PasteV1>();
cx.run(async move {
    let ask = PasteTo::new(window_id, "请继续").with_submit(SubmitKey::CommandEnter);
    paste.paste_to(Caller::default(), ask).await
}, Act::Pasted);

let interrupt = cx.client::<PasteV1>();
cx.send(async move {
    interrupt.send_key(Caller::default(), WindowKey::new(window_id)).await.map(|_| ())
});
```

- `paste_to`、`send_key` 只在用户刚点了按钮或触发命令后可用（`by_user`），后台自行调用失败并回 `unsupported`。`paste_to` 的 `text` 为空或含 NUL 回 `bad-params`。目标框禁止粘贴时改用下面的 `KeyboardV1`。
- `Pasted` 有 `Sent`、`Elevated`、`Unpermitted`、`NoTarget`、`Protected`、`Unsaved`。用 `pasted.is_sent()` 判断是否送出。`paste_to` 和 `send_key` 碰到密码框、密码管理器回 `Protected`，碰到管理员窗口回 `Elevated`。
- `paste_to` 的 `window` 填 `WindowsV1` 查到的窗口 `id`。`preserve_clipboard` 默认 `true`：先快照全格式剪贴板，临时写入标为不进剪贴板历史，粘贴前和按 `submit` 前两次核对未锁屏且前台仍是 `window`，最后在剪贴板未被他人改写时还原；快照或写剪贴板失败时什么都不按，回 `Unsaved`。`SubmitKey::CommandEnter` 在 Windows 发 `Ctrl+Enter`，在 Mac 发 `Command+Enter`。
- 在弹窗、岛页、侧翼、托盘卡、桌面卡里点按钮都能调 `paste`：先写 `ClipboardV1`，再调它。弹窗会收起（常驻的小窗只交还键盘）；岛、侧翼和桌面卡交还键盘，没钉住的岛和侧翼顺手收起，托盘卡收起。插件没开弹窗时，只有用户刚点过或触发过命令（`by_user`）才会贴。原窗口已经关了、键盘没回到原窗口，回 `Pasted::NoTarget`，不会贴进别的程序。`keyboard/v1` 打字走同一套。Mac 上按程序认原窗口，同一个程序里原窗口关了、别的窗口顶上来的情况认不出。
- 浮屿不监听用户在别的程序里按下的键。做顺序粘贴队列时，由用户在插件里触发下一条，收到 `Pasted::Sent` 回执后再把队列往前推一格。`Sent` 只表示按键发出去了，不保证目标程序接收了内容。
- Mac 发按键和核对焦点需要系统「辅助功能」权限，未授权回 `Pasted::Unpermitted`。测试里 `fuyu_plugin::fake::Fake` 默认不带 `by_user`，测点击流程用 `FakePasting::for_clicks()`，单测无用户动作拦截用 `FakePasting::default()`。

### 逐字打字和发按键 `KeyboardV1`

清单 `uses` 加 `"keyboard/v1"`，依赖 `fuyu-system-input`，类型在 `fuyu_system_input::keyboard`。适合语音听写直接敲字、远程桌面禁粘贴输入框和按键动作。

| 方法 | 参数 | 返回 |
|---|---|---|
| `type_text` | `TypeText { text: String, enter: bool }`：收起调用方打开的弹窗，向当前焦点窗口逐字输入 1 到 2000 个字符（`\n` 和 `\r\n` 按回车，`\t` 按 Tab），不动剪贴板 | `()` |
| `key_tap` | `KeyTap { key: String, modifiers: Vec<Modifier> }`：收起调用方打开的弹窗，按一次单键或组合键，`Modifier` 为 `Ctrl`、`Alt`、`Shift`、`Meta` | `()` |

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_input::keyboard::{KeyTap, Keyboard, KeyboardV1, Modifier, TypeText};

let keyboard = cx.client::<KeyboardV1>();
cx.send(async move {
    keyboard.type_text(Caller::default(), TypeText::new("你好").with_enter(true)).await?;
    let chord = KeyTap::new("k").with_modifiers(vec![Modifier::Ctrl]);
    keyboard.key_tap(Caller::default(), chord).await
});
```

- 两个方法都要求近期用户操作（`by_user`），否则回 `unsupported`。在收起弹窗前先校验参数：空串、超过 2000 个字符、含其他控制字符或未知键名回 `bad-params`。
- 密码框、密码管理器和管理员窗口回 `protected`。锁屏、没有别的程序窗口在前台、或打字途中焦点切走回 `gone`。没人调用时不挂全局钩子、不开常驻线程。
- 键名大小写不敏感：支持 `"a"`..`"z"`、`"0"`..`"9"`、`"f1"`..`"f24"`、`"enter"`、`"tab"`、`"space"`、`"escape"`、`"backspace"`、`"delete"`、`"insert"`、`"home"`、`"end"`、`"pageUp"`、`"pageDown"`、`"up"`、`"down"`、`"left"`、`"right"`、`"printScreen"`、`"pause"`，以及美式标点（`"-"`、`"="`、`"["`、`"]"`、`"\\"`、`";"`、``"`"``、`","`、`"."`、`"/"`、`"'"`）。`Modifier::Meta` 在 Windows 是 `Win`，在 Mac 是 `Command`。
- **平台限制**：Mac 需要系统「辅助功能」权限，缺少时回 `os-permission`（`permission` 为 `"accessibility"`）。Mac 没有 `Insert`、`PrintScreen`、`Pause` 和 `F21`–`F24`，调用这些键回 `unsupported`。测试用 `FakeKeyboard::for_clicks()` 模拟点击后的调用，加 `.for_macos()` 可在任意机器上检查 Mac 不支持的键。

要在用户划词的当下就知道，订阅 `picked` 事件。用户在别的程序里拖选，或双击、三击选中文字后来一条 `Picked { selection, at, app }`：

```rust
cx.watch(SelectionV1::picked(), (), Act::Picked);
```

- `selection` 是 `Selection::Text`。`app` 是划词时前台的程序，认不出时为空。
- `at.x`、`at.y` 是松开鼠标的位置，`at.bounds` 是选中文字的外框，程序不告诉时为空。单位和 `windows/v1` 的 `Bounds` 相同：Windows 是物理像素，macOS 是点，主屏左上角为 `(0, 0)`。
- 只靠系统的辅助功能读，不碰剪贴板，也不替用户按复制键。读不出选区的程序（不少终端、游戏、自绘界面）不来事件，这时仍可用带 `takes_selection` 的快捷键。
- 密码框、密码管理器和浮屿自己的窗口不来事件（macOS 上浮屿不抢焦点的窗口不一定认得出）。Windows 上以管理员身份运行的窗口读不到。macOS 要先在系统设置里给浮屿辅助功能权限。
- 只是尽力判断：拖的是窗口或滚动条、程序里又留着旧选区且不给外框时，可能多来一次。
- 没有插件订阅时不读鼠标。测试里用 `fake.emit(SelectionV1::picked(), &picked)` 推一条。

### 鼠标热区 `PointerMonitorV1`

做屏幕边缘触发条、角落热区用它。`Cargo.toml` 的 `uses` 写 `pointer-monitor/v1`，依赖 `fuyu-system-input`。

```rust
use fuyu_system_input::pointer::{PointerMonitorV1, Region, SetRegions};

cx.watch(PointerMonitorV1::region(), (), Act::Crossed);
let pointer = cx.service::<PointerMonitorV1>();
let edge = Region::new("top".into(), 760, 0, 400, 4).with_enter_delay_ms(200);
cx.run(
    async move { pointer.set_regions(Caller::default(), SetRegions::new(vec![edge])).await },
    Act::Watching,
);
```

| 成员 | 说明 |
|---|---|
| `set_regions(SetRegions { regions })` | 整批换掉本插件的热区，空列表是清掉。最多 32 个，`id` 不重复、不超过 128 字节，宽高大于 0，否则报 `bad-params` |
| 事件 `region` | `RegionCrossed { id, entered, x, y, left_down }`：进一次、出一次。`enter_delay_ms`、`leave_delay_ms` 是要停够多久才算，最多 5000 |
| 事件 `moved(MoveWatch { throttle_ms })` | `PointerAt { x, y, left_down }`：鼠标动了。间隔 25 到 2000 毫秒，`0` 是 25 |

- 坐标单位和 `windows/v1` 的 `Bounds` 相同。屏幕的位置和大小从 `screen/v1` 的 `displays` 拿。
- 浮屿每 25 毫秒看一次鼠标，只在有插件订阅了 `moved`，或既登记了热区又订阅了 `region` 时才看。很快划过热区可能看不到。
- 锁屏时，以及鼠标在被全屏程序盖住的屏幕上时，算作不在任何热区里，`moved` 也不来。
- 插件停用后热区自动撤掉。

### 全局快捷键 `HotkeyV1`

固定的快捷键写清单的 `commands` 就够。运行时才知道键是什么时用它：

| 方法 | 参数 | 返回 |
|---|---|---|
| `register` | `Register { id: String, accelerator: String, force: bool }`：如 `Ctrl+Alt+T`；`force` 抢 `Win+V`、`PrintScreen` | `()` |
| `unregister` | `Unregister { id: String }` | `()` |
| `conflicts` | `Check { accelerators: Vec<String> }` | `Conflicts { conflicts: Vec<Conflict> }`，`Conflict { accelerator, reason }`，`reason` 是 `Reason::Invalid` 或 `Taken` |
| `record`、`stop_recording` | `()`：录用户下一次按的键 | `()` |
| `grab` | `Grab { id: String }`：暂时占住 `Esc` | `()` |

订阅 `pressed()`、`released()` 来 `Hit { id }`，`recorded()` 来 `Recorded { accelerator: Option<String> }`。

## 10. 联网

```toml
fuyu-system-net = { path = "<sdk>/system/net" }
```

`net/v1` 发请求用分段返回的方法 `request`：先来一段 `Head`（状态码、响应头），再是若干 `Text`，最后 `End`。用 `collect` 收齐：

```rust
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_net::net::{Chunk, Net, Request};

async fn get(net: Arc<dyn Net>, url: String) -> Result<String, Failure> {
    let request = Request {
        url,
        headers: vec![("User-Agent".into(), "my-plugin".into())],
        total_timeout_ms: 15_000,
        ..Request::default()
    };
    let (out, heard) = collect::<Chunk>();
    net.request(Caller::default(), request, out).await?;
    let mut body = String::new();
    for chunk in heard.take()? {
        match chunk {
            Chunk::Head { status, .. } if status / 100 != 2 => return Err(Failure::new("http", format!("HTTP {status}"))),
            Chunk::Text { text } => body.push_str(&text),
            _ => {}
        }
    }
    Ok(body)
}
```

```rust
Act::Refresh if !self.loading => {
    self.loading = true;
    let net = cx.service::<NetV1>();
    cx.run(get(net, URL.to_owned()), Act::Got);
}
Act::Got(got) => {
    self.loading = false;
    match got {
        Ok(body) => self.take(&body),
        Err(failure) => self.problem = failure.message,
    }
}
```

- `#[serde(skip)] Got(Result<String, Failure>)`。
- 404、500 不算调用失败，要自己看 `status`。连不上才是 `Err`。
- `method` 空着是 `GET`；请求体是 `body: vec![Part::Text { text }]`。
- 只支持 `http` 和 `https`。系统代理和证书由主程序处理。
- 解析 JSON 在 `[dependencies]` 加 `serde_json = "1"`。

### 只许公网地址

替用户抓取外部网页（如取网页标题）时，在 `Request` 上打开 `.with_public_only(true)`（默认关）。主程序会拒绝回环、内网、链路本地、保留段及本地域名（回 `protected`），初始地址和重定向的每一跳、DNS 解析出的每个地址都会查（只要有一个不是公网就整次拒绝），并直接连接查过的地址防止 DNS 重绑定。开启后自动跳过用户和系统代理以保证本机校验生效，同时传入 `ProxyChoice::Url` 回 `bad-params`。用户的代理软件把域名解析成假地址（`198.18.0.0/15`）时，只有 443 端口的 `https` 能通，靠证书认站点。Windows 和 macOS 都支持；旧主程序会忽略未知字段，依赖此保护的插件应在清单里写明 `min_fuyu`。测试用 `FakeNet::asked()` 检查 `public_only`。

```rust
use fuyu_plugin::{Failure, api::Caller, collect};
use fuyu_system_net::net::{Chunk, Net, Request};

async fn fetch_public(net: &dyn Net, url: String) -> Result<String, Failure> {
    let request = Request::new(url).with_public_only(true).with_total_timeout_ms(10_000);
    let (out, heard) = collect::<Chunk>();
    net.request(Caller::default(), request, out).await?;
    Ok(heard.take()?.into_iter().filter_map(|c| match c {
        Chunk::Text { text, .. } => Some(text),
        _ => None,
    }).collect())
}
```

### 下载和网络状态

把 `net/v1` 写进清单。用 `cx.watch(NetV1::status(), (), Act::Network)` 订阅。先收到一份 `Status`，之后只报变化。用 `cx.unwatch(watch)` 退订。`online` 表示系统有联网路径，不保证某个站点可用。`metered` 为 `Some(true)` 时按流量计费或开了低数据模式，`None` 表示查不到或已断开。

```rust
use fuyu_plugin::{Failure, api::Caller, each};
use fuyu_system_net::net::{Download, Net, Progress};

async fn fetch(net: &dyn Net, urls: Vec<String>, sha256: String) -> Result<(), Failure> {
    let ask = Download { urls, path: "map.bin".into(), size: 4096, sha256 };
    let (out, handled) = each(|p: Progress| println!("{} / {:?}", p.received, p.total));
    net.download(Caller::default(), ask, out).await?;
    handled.done()
}
```

给一到四个同一文件的地址。主程序用最先返回有效数据的那个，沿用用户代理和系统证书。路径相对插件数据目录，父目录要先建好。`size` 是估计的字节数，超过两倍就停。`sha256` 用可信来源给的 64 位十六进制摘要。只有 `done` 为真时才替换好了目标文件。校验不符回 `damaged`，丢弃坏数据。

点取消按钮时调 `net.cancel_download(Caller::default(), "map.bin".into()).await`，原调用回 `gone`。也可以直接丢掉下载 future。停用插件或超过一小时也会停。下次用同一路径和摘要会尝试续传，服务器不支持就从零开始。测试用 `FakeNet::answer_download` 排好进度或错误，`downloads()` 看下载记录，`fake.emit(NetV1::status(), &status)` 模拟断网。

### 本机小服务和网页钩子

清单写 `http-server/v1`，类型在 `fuyu_system_net::http_server`。主程序只在回环地址 `127.0.0.1` 监听，固定拦截带 `Origin` 的网页请求和 `Host` 不符的请求（回 `403`）。每个挂载点都必须验口令，不能关掉鉴权；不填 `auth` 时由主程序生成当前会话的随机 `Bearer` 令牌，也可以通过 `Mount::with_auth` 换成插件自己的请求头、路径口令或 HMAC-SHA-256 签名校验。Windows 和 macOS 均支持，无平台差异。

```rust
use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_net::http_server::{Auth, HttpServer, Mount, Mounted, Response};

async fn mount_hook(http: &dyn HttpServer, secret: String) -> Result<Mounted, Failure> {
    let fallback = Response::new().with_status(504);
    let auth = Auth::hmac("x-hub-signature-256", secret).with_prefix("sha256=");
    http.mount(Caller::default(), Mount::new("/hooks".into(), fallback).with_auth(auth)).await
}
```

- **四种自定义口令**。口令或签名密钥至少 16 字节（`MIN_SECRET_LEN`），空白、过短或把凭证放在 `Host`、`Content-Type` 等常规头里会直接回 `bad-params`：
  - `Auth::bearer(token)`：验 `Authorization: Bearer <token>`，`Mounted.token` 原样返回该令牌，转发给插件时自动剥掉 `Authorization` 头。
  - `Auth::header(name, token)`（可接 `.with_prefix("Token ")`）：验指定请求头，转发时剥掉该请求头。
  - `Auth::path(token)`：验挂载路径下的第一段 `/<token>`；`Mounted.url` 已拼好 `/<token>`，交给插件的 `Request.path` 已去掉这一段。
  - `Auth::hmac(header, secret)`：验请求头里的 HMAC-SHA-256 签名（默认 64 位十六进制，`.with_encoding(DigestEncoding::Base64)` 切 Base64；默认签原始请求体，`.with_parts(...)` 可按顺序拼接 `Text`、`Header`、`Method`、`Path`、`Query`、`Body`、`BodySha256`，非空时必须含 `Body` 或 `BodySha256`）。`Mounted.token` 为空串。
- **收请求和重启恢复**。在 `start` 里订阅 `HttpServerV1::request()` 和 `HttpServerV1::gone()`，再调 `pending(())` 接回还在等待的请求，用 `respond(Respond::new(id, response))` 回答。超时、插件停用或卸载时自动回 `fallback`。
- **假宿主模拟**。测试里挂 `FakeHttpServer`，用 `http.send(port, "POST", "/hooks/push", &[("x-hub-signature-256", &sig)], body)` 模拟本机请求（校验 `Host`/`Origin` 和四种 `Auth`，返回 `Result<Request, u16>`），通过后再 `fake.emit(HttpServerV1::request(), &req)` 送进插件。

### 查本机监听端口 `SocketsV1`

清单 `uses` 加 `"sockets/v1"`，接口在 `fuyu_system_net::sockets`：

| 方法 | 参数 | 返回与平台 |
|---|---|---|
| `listening_of` | 进程号 `u32` | `Vec<Listening { address, port }>`，IPv4 和 IPv6 都有，排好序、不重复。Windows 和 macOS 支持；进程不在、没监听，或 macOS 上是别的用户的进程，回空 |
| `listeners` | IPv4 端口 `u16` | `Vec<Listener { pid, address }>`。只有 Windows 支持，macOS 回 `unsupported` |

```rust
use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_net::sockets::Sockets;

async fn local_ports(sockets: &dyn Sockets, pid: u32) -> Result<Vec<u16>, Failure> {
    let all = sockets.listening_of(Caller::default(), pid).await?;
    Ok(all.into_iter().filter(|at| at.address == "127.0.0.1").map(|at| at.port).collect())
}
```

测试用 `FakeSockets::set_of(pid, …)` 排 `listening_of` 的回答，用 `set(port, …)` 排 `listeners` 的。

### 连本机命名管道和域套接字 `IpcV1`

清单 `uses` 加 `"ipc/v1"`，接口在 `fuyu_system_net::ipc`（客户端，不做监听）。Windows 连 `\\.\pipe\<名称>`（也认 `//./pipe/<名称>`），macOS 连绝对路径的 Unix 域套接字（如 `/tmp/app.sock`）；传了当前系统不支持的地址类型报 `unsupported`。`Open::new` 默认打开 `same_user = true`（只连当前登录用户启动的服务，不属于同一用户报 `protected`），需要连系统服务时用 `.with_same_user(false)`。

```rust
use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_base::Bytes;
use fuyu_system_net::ipc::{Close, Ipc, Open, Read, Write};

async fn ping(ipc: &dyn Ipc, address: &str) -> Result<Bytes, Failure> {
    let id = ipc.open(Caller::default(), Open::new(address, 5_000)).await?.id;
    let reply = async {
        ipc.write(Caller::default(), Write::new(id, Bytes(b"ping\n".to_vec()))).await?;
        Ok(ipc.read(Caller::default(), Read::new(id, 4096, 5_000)).await?.data)
    }
    .await;
    let _ = ipc.close(Caller::default(), Close::new(id)).await;
    reply
}
```

- 每个插件最多同时开 16 条（`MAX_OPEN`），连接归本次运行所有，插件停用、重载或崩溃时主程序自动收回并唤醒等待者报 `gone`。
- 内联单次最多写 1 MiB（`MAX_WRITE`）、读 256 KiB（`MAX_READ`）。大块数据不进插件内存，改用 `write_blob` / `read_blob`（单次上限 64 MiB，`MAX_BLOB`）配合 `blob/v1` 分段流式读写。
- 测试用 `FakeIpc::keeping(blobs)`，配合 `serve`、`serve_other_user`、`refuse`、`send`、`cut`、`release` 模拟成功、跨用户拒绝、`unsupported` 和中途停用。

### WebSocket 长连接和局域网设备发现

WebSocket 用 `fuyu_system_net::links` 的 `LinksV1`，清单 `uses` 加 `"links/v1"`。连接由主程序持有，插件空闲收起或重载期间不断开，消息按连接顺序暂存。

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_base::Bytes;
use fuyu_system_net::{
    links::{Dial, Happened, Hold, Links, LinksV1, Send},
    net::ProxyChoice,
};

let watch = cx.watch(LinksV1::happened(), (), Act::Link);
let links = cx.service::<LinksV1>();
cx.send(async move {
    let dial = Dial::new()
        .with_name("ha".into())
        .with_url("ws://192.168.1.10:8123/api/websocket".into())
        .with_headers(vec![("Authorization".into(), "Bearer token".into())])
        .with_protocols(vec!["ha.v1".into()])
        .with_proxy(ProxyChoice::Direct);
    links.dial(Caller::default(), dial).await
});
```

- `Dial` 的 `headers` 填额外握手头，不能覆盖 `Host`、`Upgrade`、`Connection` 和 `Sec-WebSocket-*`；子协议用 `protocols`，填了之后对方必须选中其中一个，否则连不上。请求头最多 32 条、合计 8 KiB，只能用可见 ASCII 字符。`proxy` 默认走用户代理（`ProxyChoice::User`），直连局域网设备设 `ProxyChoice::Direct`，指定代理设 `ProxyChoice::Url { url }`；回环地址始终直连。
- 拨通来 `Happened::Dialed { link, name, .. }`。设备握手通过后调 `links.hold(Caller::default(), Hold::new().with_link(link))`（`for_ms` 为 `0`），断线重拨的退避时长就会重置回 1 秒。停拨调 `hang_up`。
- 发文字用 `Send::new(link, text)`，发二进制帧用 `Send::binary(link, Bytes::new(bytes))`。同一帧只能填一种，单帧最多 512 KiB。收文字来 `Happened::Message { link, text, .. }`，收二进制来 `Happened::Binary { link, data, .. }`。`listen` 接进来的连接一样收发二进制帧；以前收到二进制帧会以 1003 断开，现在改为交给插件。
- 测试用 `FakeLinks`：`seen().dials`、`seen().sent`、`seen().sent_binary` 查看记录，用 `fake.emit(LinksV1::happened(), &Happened::binary(link, Bytes::new(vec![1, 2])))` 送入事件。

局域网 mDNS 浏览用 `fuyu_system_net::lan` 的 `LanV1`，清单 `uses` 加 `"lan/v1"`：

```rust
use fuyu_system_net::lan::{Browse, LanV1};

let watch = cx.watch(LanV1::discovered(), Browse::new("_hap._tcp"), Act::Found);
```

- `service` 填 `_hap._tcp`、`_http._tcp` 或带子类型的 `_light._sub._hap._tcp`（末尾带 `.local` 也认）。
- 收到 `Found { name, host, addresses, port, txt, gone, .. }`。新发现或地址、端口、`TXT` 变化时 `gone` 为 `false`；设备发告别包或记录过期时 `gone` 为 `true`。退订或停用插件立即释放套接字，不留后台轮询。一个插件最多同时搜 16 种服务。测试用 `fake.emit_for(LanV1::discovered(), Browse::new("_hap._tcp"), &found)`。
- **平台支持**：Windows 和 macOS 均支持 `links/v1` 与 `lan/v1`，没有不支持的平台。调试版未设 `FUYU_NEXT_LAN=1` 时 `lan/v1` 默认只走本机回环以免弹系统防火墙框，正式版直接在局域网网卡收发。

## 11. 文案

用户看得见的字全放 `text/zh.toml` 和 `text/en.toml`，两份的键一样：

```toml
[page]
total = "{n} 条"
empty = "还没有内容"
```

```rust
const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };
```

用 `env.t("page.empty")`、`env.tf("page.total", &[("n", &count)])`。没有这个键时界面上显示键本身。

句子里要写全局快捷键时用 `env.shortcut("Ctrl+Shift+1")`，Mac 上写成 `⌃⇧1`，别的系统原样；文案里留 `{key}` 占位，不把键写死：用户会改键，也会清空。自己的命令现在绑着哪个键，从 `commands/v1` 的 `list(())` 里找自己的插件和命令，看 `key`（没绑是 `None`，这时换一句不提键的话），变了来 `changed`；写法照 `plugins/screenshot`。按钮和菜单的 `.shortcut(…)` 由主程序画，不用换。

语言在浮屿启动时按系统语言定（中文或英文，`cx.locale()` 是 `zh-CN` 或 `en`），运行中不会变，也没有通知；改了系统语言要重启浮屿。所以收起条、横幅里放好的字不会停在旧语言。

文件只认这几样：`[段]`、`键 = "文字"` 或 `键 = '文字'`、整行 `#` 注释。双引号里能用 `\n` `\t` `\"` `\\`。不能有行尾注释、多行字符串、数组、重复的键。

清单里的名字不走这两份文件，直接写 `{ zh = "…", en = "…" }`。

## 12. 测试

`fuyu_plugin::fake::Fake` 是假主程序，`cargo test` 直接在本机跑，不用开浮屿。

```rust
use std::sync::Arc;

use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Validators};
use water::Water;

const CARGO: &str = include_str!("../Cargo.toml");

#[test]
fn refreshes_when_the_timer_rings() {
    assert_texts(Water::TEXT);
    let net = Arc::new(FakeNet::default());
    net.answer(vec![
        Chunk::Head { status: 200, url: String::new(), headers: Vec::new(), not_modified: false, validators: Validators::default() },
        Chunk::Text { text: "42".into() },
        Chunk::End { bytes: 2 },
    ]);
    let mut fake = Fake::<Water>::new()
        .manifest(CARGO)
        .serve::<NetV1>(net.clone())
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();
    let page = Surface::page("main");
    let due = Due::new("tick".into(), 1, 0, 0);
    assert_eq!(fake.emit(TimerV1::due(), &due), 1);
    assert!(fake.texts(&page).contains(&"42".to_owned()));
    assert_eq!(net.asked().len(), 1);
}
```

- 一定写 `.manifest(CARGO)`：它按清单给设置默认值，并检查往没声明的接入点放东西。
- 启动前可以接：`.locale("en")`、`.system("macos")`、`.setting("goal", 5)`、`.state(json)`、`.at(毫秒)`、`.utc_offset(分钟)`、`.serve::<契约>(假实现)`。默认中文、`windows`。
- 时间是固定的，只有 `fake.pass(毫秒)` 往后拨，定时器不会自己响，要 `fake.emit(TimerV1::due(), &due)`。
- `.at(毫秒)` 给的是 **UTC** 时刻，不给是 `1_800_000_000_000`（UTC 2027-01-15 08:00）。本地时间是它加时区偏移，偏移默认东八区（`480`），不跟着跑测试的电脑走；用 `.utc_offset(分钟)` 改，东正西负。
- `FakeNet` 按 `answer` 排队的顺序回答，没排到的请求失败（`unreachable`）。排队要在请求发出之前：`start` 里就联网的，`answer` 写在 `start()` 之前。
- 别的订阅也用 `emit`，返回收到的订阅数。
- 没给假实现的调用留在 `fake.calls()`，用 `fake.reply(id, &值)` 或 `fake.fail(id, "code", "原因")` 回。

操作界面（按钮、开关都按画面上的字找，默认是中文）：

| 做什么 | 方法 |
|---|---|
| 点按钮 | `click(&page, "加一")`（字或读屏名字） |
| 点列表的一行 | `tap(&page, 行 id)` |
| 开关 | `toggle(&page, 开关的字, true)` |
| 滑条 | `slide(&page, 名字, 50.0)` |
| 把行拖到别的程序里 | `drag_out(&page, 列表, &["行 id"])` |
| 输入框打字，不按回车 | `type_into(&page, key, "字")`：走 `.on()` |
| 输入框打字并回车 | `submit(&page, key, "字")` |
| 改表单一行 | `fill(&page, 行的 key, 值)` |
| 命令 | `command("drink")`；带选中的文字 `command_with("quote", &Selection::text("一句话"))` |
| 页面显示、隐藏 | `show(&page)`、`hide(&page)` |

带 `confirm` 的按钮和真的一样要点两次。`asking(&page)` 列出正在问的那几句话，`escape()` 给刚点过的按钮按 Esc：

```rust
fake.click(&page, "删掉 元旦");
assert_eq!(fake.asking(&page), ["确定删掉？"]);
assert_eq!(fake.plugin().days.len(), 1);
fake.pass(4_000);
assert!(fake.asking(&page).is_empty());
fake.click(&page, "删掉 元旦");
fake.click(&page, "确定删掉？");
assert!(fake.plugin().days.is_empty());
```

整页按 Esc 用 `escape_page(&page)`：先取消正在问的按钮，没有就做 `.on_escape` 写的动作；返回 `false` 是谁都没收，岛会收起来。

下拉、单选多选、标签条、横幅按钮、收起条点击没有专门的方法，直接发动作：

```rust
use fuyu_plugin::api::UserAct;
use fuyu_plugin::view::Action;

fake.act(&page, UserAct::new(Action::of(&Act::Tab)).with_value(Some("done".into())));

let banner = fake.banner("remind").expect("banner");
let pressed = UserAct::new(banner.buttons[0].on.clone());
fake.act(&Surface::new(Point::Banner, "remind"), pressed);
```

（`Act` 要 `pub`；`Point` 在 `fuyu_plugin` 里。）

读结果：`fake.plugin()`（状态）、`fake.texts(&page)`、`fake.render(&page)`、`fake.rows(&page, 列表 id, 0, 60)`、`fake.row_texts(&page, 列表 id, 0, 60)`、`fake.trail(id)`、`fake.banner(id)`、`fake.saved()`、`fake.take_edits()`、`fake.stop()`（返回存下的状态，可以喂给下一个 `.state()` 模拟重启）。

`texts` 收的是文字、按钮、行标题、开关、滑条名、输入框的值、区块标题、空状态、大数字、文字角标；`time_text`、标签名、表单行标题不在里面。

菜单、行菜单、改名、看一行、图片、提示条各有一个方法：

```rust
fake.pick(&page, "更多操作", "导出");
fake.pick_row(&page, "clips", &["a", "b"], "删除");
fake.rename(&page, "clips", "a", "新名字");
fake.peek(&page, "clips", "a", true);
fake.press_image(&page, "封面");
assert!(fake.toast(&page, "delete-a").is_some());
fake.undo(&page, "delete-a");
fake.expire(&page, "delete-a");
```

多行框也用 `type_into`、`submit`；看图框转方向是 `fake.turn(&page, "地图", 1)`，表单开始录键是 `fake.listening(&page, "open", true)`，录到的键用 `fill` 交。

`pick` 按菜单的读屏名字或按钮上的字找菜单，按项的字找项。弹层里面的东西不用先打开，`click`、`toggle`、`texts` 直接找得到。

`rows` 和 `row_texts` 对 `List::of` 和只报总数的 `list` 都管用，取第 `from` 到 `to`（不含）行；列表 id 写错会直接失败并列出这一页有哪些列表。`click` 找不到只由 `rows` 给出的行里的按钮，这种直接发动作。

测试里用 `json!` 的话，在 `[dev-dependencies]` 加 `serde_json = "1"`。

界面通用检查用 `fake.audit(&surface)`，配合 `fuyu_plugin::fake::LOCALES` 在中英两种语言下各跑一遍，把这一块界面上的四类问题一次收齐报出：

```rust
use fuyu_plugin::fake::{Fake, LOCALES};
use fuyu_plugin::Surface;

for locale in LOCALES {
    let mut app = Fake::<Water>::new().manifest(CARGO).locale(locale).start();
    app.audit(&Surface::page("main"));
}
```

- 查四类：漏翻的 `段.键`、没填上的 `{占位}` 和英文界面残留的汉字；缺读屏名字的图标按钮、标签页、选项、下拉项、菜单项；悬停或按住才打开的弹层里放了能点的东西；不换行横排（`row` 未开 `.wrap()`）在 440 像素窄内容区下的溢出。
- 拖入、拖出文件和悬停卡上的按钮当作快捷方式，这里不查；同一件事能不能只用键盘做完，要自己写测试。
- 虚拟列表会自动通过 `rows` 取前 50 行一并查；收起条、横幅、浮条、悬停卡也可传入对应的 `Surface` 检查。
- **测试数据请用英文**（例如标题、文件名、接口返回的假数据），否则 `en` 语言检查会把测试数据里的汉字当作漏翻报错。窄窗口宽度按字符数和固定内边距估算，不是真实字体排版宽度。

## 13. 清单

`[package.metadata.fuyu]` 里：

| 键 | 内容 |
|---|---|
| `id` | `@作者/名字`，必填。名字和包名一致 |
| `runtime` | `"rust"` 表示 Rust 插件，`"node"` 表示 Node 插件。省略按 `"rust"` 处理 |
| `uses`、`provides` | 调用和提供的服务，例如 `["timer/v1"]`。`uses` 打包时自动补。见第 9 节 |
| `title`、`summary` | `{ zh, en }`，必填 |
| `icon` | 图标文件，例如 `assets/icon.svg`，必填。用没有底色的单色线条：岛上只取形状、按文字颜色画，带底色块的会变成一个实心方块 |
| `categories` | 至少一个，例如 `["tools"]` |
| `keywords` | 搜索词 |
| `systems` | 只支持一个系统时写 `["windows"]` 或 `["macos"]` |
| `memory_mb` | 内存上限，默认 64，最多 512，超了装不上 |
| `points`、`commands`、`settings`、`settings_groups`、`settings_blocks` | 见第 5 至 7 节。`settings.page/v2` 的声明和取行见[自画设置块](#自画设置块)。命令里的 `mac_menu_item` 和 `mac_menu_anchor` 见[点 Mac 菜单栏项目打开弹窗](#点-mac-菜单栏项目打开弹窗) |
| `own_look` | 写 `true` 表示插件有自己的配色，设置里给用户一个关掉它的开关。见[整块的底和整页配色](#整块的底和整页配色) |
| `part_of` | 这个插件是谁的子插件，写主插件的完整 ID，例如 `"@fuyu/agents"`。见[给别的插件写子插件](#给别的插件写子插件) |
| `parts` | 从市场装这个插件时一起装的子插件，最多 32 个完整 ID。只带同一个作者的，用户卸过的不再带 |
| `requires` | 没有就用不了的服务，写服务名，例如 `["media/v1"]`，最多 8 个。见[要别的插件配合](#要别的插件配合) |
| `better_with` | 有了更好、没有也能用的服务，每项写 `service`、`zh`、`en`，最多 8 项。见[要别的插件配合](#要别的插件配合) |
| `listens` | 浮屿一启动就要替插件听着的东西，插件没在跑也记得住。现在只有 `["clipboard"]` |
| `hooks` | 这个插件要接哪几家 AI 的钩子（审批、提问和状态），例如 `["claudeCode"]`，和 `relay/v1` 的 `agent` 写法一样。几个插件都写了同一家，默认给先装的，用户在设置里能换 |

版本、许可、仓库地址取 `[package]` 的 `version`、`license`、`repository`。

先跑一遍 `plugin check`。清单允许扩展字段，拼错的可选键有可能被当成扩展字段。写了没效果时再对一遍键名。

包里只带 `plugin.wasm`、生成的 `plugin.toml`、`assets/` 整个文件夹、`README.md`、`CHANGELOG.md`、`LICENSE`。

## 14. 大小

`plugin build` 会打印 `plugin.wasm` 的字节数。`plugin check` 量到超过 600 KB（614400 字节）时提醒，超过 1 MB（1048576 字节）时报错。仓库对未登记为大插件的包另有 600 KB 的硬限制。

需要缩小体积时，优先用 `cx.client::<服务契约>()` 并引入对应的服务 trait，让编译器移除没有调用的方法。需要传给接收动态接口的代码时仍用 `cx.service`。

浮屿源码工作区还会对超过 600 KB 的 Rust 插件调用 `fuyu-wasm-opt`。首次构建工具需支持 C++20 的编译器，打包保留优化前后较小的一份。只有包含该工具且在 `[workspace.metadata.fuyu]` 中设置了 `optimize-wasm = true` 的工作区需要这一步。独立模板默认沿用原有工具链。

包目录里的文件合计最多 100 MB，文件和子目录合计最多 5000 项。检查源码时只统计已有的 wasm、资源和随包说明文件。要核对整包，请直接检查打好的目录。

包变大多半是新加了依赖：正则、时间库、图片处理这类最占地方，能用系统服务或手写几行的就别引。

用 `service!` 声明的服务，只用几个方法时，可以导入服务 trait，换成 `cx.client::<某某V1>()`。这个客户端静态分派，编译器可以裁掉没用的方法。请求、答复、分段规则和时限都来自原契约。清单的 `uses` 和测试里的假实现不变。要把客户端传给收 `Arc<dyn Timer>` 的旧函数，仍用 `cx.service::<TimerV1>()`。用 `compatible_service!` 声明的服务（如 `NetV1`）也用 `cx.service`。

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{Pace, Timer, TimerV1};

let timer = cx.client::<TimerV1>();
let mut pace = Pace::with_wait(timer.clone());
cx.run(async move {
    pace.rest().await;
    timer.now(Caller::default(), ()).await
}, Act::ReadClock);
```

## 15. 出错了怎么办

### 编译

| 看到 | 原因和办法 |
|---|---|
| `expected Text, found Button` 一类 | `column`/`row` 里混了种类：第一个 `Node::from(…)`，其余 `.into()` |
| `can't find crate for core`、提到 `wasm32-wasip1` | `rustup target add wasm32-wasip1` |
| `Serialize`、`Deserialize` 没实现 | 状态字段和动作里的类型要能序列化；存不了的标 `#[serde(skip)]` |
| `borrowed value does not live long enough`（`cx.run` 处） | 任务里别借 `self`，先 `clone` 出来再 `async move` |

### `plugin build`

| 看到 | 办法 |
|---|---|
| `missing [package.metadata.fuyu]` | 清单没写 |
| `[package.metadata.fuyu] missing field …` / `unknown variant …` | 缺必填键；`points` 的 `kind`、设置的 `kind` 写错 |
| `id must be @author/name` | id 只能小写字母、数字、连字符 |
| `needs both zh and en` | `title`、`summary` 中英都要 |
| `icon not found` | `icon` 指的文件不存在 |
| `categories is empty` | 至少写一个 |
| `listed twice` | 接入点、命令、设置的 id 重复 |
| `show_if of setting …` | 条件里的键不存在、绕成了圈，或者 `is` 是那一项不会有的值 |
| `no wasm; add the cdylib crate type` | `[lib]` 的 `crate-type` 被删了 |
| `nsh was not found` / `NSH … too new` | 编原生页面要的命令行没装，或版本不对，照提示里的命令装。见[用原生页面画窗口](#用原生页面画窗口) |

### 测试

| 看到 | 原因和办法 |
|---|---|
| `没有按钮 X`、`没有开关 X` | 字对不上：默认是中文，看 `text/zh.toml`；或按钮此时没画出来 |
| `按钮 X 现在点不了` | 它 `disabled` 或 `busy`，多半是请求还没回来 |
| 点了删除什么都没变 | 按钮带 `confirm`，要点第二次 |
| `没有列表 X` | 列表 id 写错，或这时画的是空状态 |
| `清单的 points 里没有 …` | 把这个接入点和 id 写进 `points` |
| `界面超过 …`、`两个一样的 id`、`没有读屏名字` | 见第 4 节最后 |
| `两份文案的键不一样` | 两个 toml 对齐 |
| `text/zh.toml: <某一行>` | 那一行不是第 11 节认的写法 |
| `插件启动失败` | 存下的状态读不回：结构体加 `#[serde(default)]` |
| 点了没反应，日志有 `unknown action` | 控件上挂的动作标了 `#[serde(skip)]` |
| `假实现要当场回答` | 自己写的假服务里不能等 |
| `来回发了一千轮还没停` | 动作里无条件又触发自己 |
| 设置读出来是 0 或 `false` | 测试没接 `.manifest(CARGO)`，或键名写错 |

## 16. 现在还没有的

- 单行输入框没有日期选择和手动标红。日期可以用表单的 `Date` 或月历。
- Markdown 不会替插件下载网络图片。单独的 `image` 节点支持符合第 4 节要求的 HTTPS 网址。
- 插件不能主动开关弹层。提示条跟着页面显示。没查到全岛共用的提示条，也没查到任意块的右键菜单。
- 插件改自己的设置见[插件改自己的设置](#插件改自己的设置)，别的插件的设置改不了。
