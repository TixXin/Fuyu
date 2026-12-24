# 写浮屿插件

只看这一份和 `fuyu plugin new` 生成的文件夹就能写插件。插件用纯 Rust 写，编成 `.wasm`，跑在沙箱里。需要什么能力就直接用，没有要申请的权限。

设计里有、现在还用不了的东西，都收在最后一节「现在还没有的」。

## 1. 准备和命令

需要：Rust 1.88 以上，加编译目标（`rustup target add wasm32-wasip1`），加一份浮屿源码。开发包还没发到 crates.io，只能按路径引用。

下面的 `<sdk>` 是源码里的 `src/fuyu/sdk`。已经建好的插件，看它 `Cargo.toml` 里 `fuyu-plugin = { path = ".../plugin" }`，去掉末尾的 `/plugin` 就是。

命令行 `fuyu` 从源码跑，记作 `FUYU`：

```bash
cargo run --manifest-path <sdk>/../Cargo.toml -p fuyu-command --
```

| 做什么 | 命令 |
|---|---|
| 新建插件 | `FUYU plugin new <文件夹> --sdk <sdk> [--author <名字>]` |
| 测试（在插件文件夹里） | `cargo test` |
| 打包 | `FUYU plugin build <插件文件夹>` |
| 盯着文件，改了就重编 | `FUYU plugin dev <插件文件夹>` |

- 一定要带 `--sdk`。不带的话依赖写成 crates.io 上的版本号，拉不到。
- 文件夹名就是插件名：小写字母开头，只含小写字母、数字、连字符。插件 id 是 `@<author>/<文件夹名>`，定了就别改。
- `plugin build` 打印包在哪、`plugin.wasm` 多少字节。默认在 `target/fuyu/<名字>/`，可以用 `--out <目录>` 和 `--target-dir <目录>` 改。
- 命令要排队或改目录的环境（例如浮屿仓库自己要求 `pnpm heavy -- cargo …`），照那边的规矩包一层就行。

在真的浮屿里看：用 `--out <某目录>/<名字>` 打包，再带环境变量 `FUYU_NEXT_PLUGINS=<某目录>` 启动从源码编的开发版（`src/fuyu/app`，只有调试版认这个变量），启动时会装上里面的每个包。

## 2. 文件夹里有什么

| 文件 | 内容 |
|---|---|
| `Cargo.toml` | 依赖和清单 `[package.metadata.fuyu]` |
| `src/lib.rs` | 状态、界面、动作，末尾一行 `fuyu_plugin::export!(你的类型);` |
| `text/zh.toml`、`text/en.toml` | 中英文案 |
| `assets/icon.svg` | 图标 |
| `tests/*.rs` | 用假主程序的测试 |
| `README.md`、`CHANGELOG.md` | 会打进包里 |

模板里的类型叫 `Counter`，可以改名（`lib.rs` 末尾和 `tests/` 里一起改）。`[lib]` 的 `crate-type = ["cdylib", "rlib"]` 不能删。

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
| `rows(&self, surface, list, from, to, env)` | 长列表要行 |
| `stop(&mut self, cx)` | 要停了 |

`cx` 能做的事（读的那几样 `env` 也有）：

| 调用 | 作用 |
|---|---|
| `cx.t(键)`、`cx.tf(键, 值)` | 文案 |
| `cx.setting::<T>(键)` | 读设置 |
| `cx.now_ms()`、`cx.local_ms()` | 现在的毫秒时刻，UTC、本地 |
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
| `cx.edit(surface, 输入框的 key, Edit::Clear)` | 清空或改输入框里的字 |

`println!` 和 `eprintln!` 打的字进插件日志。

### 存不下来和读不回来

- 结构体上写 `#[serde(default)]`。以后加字段才读得回旧状态；读不回时插件启动失败。改一个字段的类型同样读不回，要改就换个字段名。
- 能重新取到的东西（缓存、订阅号、正在加载的标记）标 `#[serde(skip)]`。注意插件闲 10 分钟会被收起来，下次起来这些字段是空的。
- 状态最多 1 MB，超了主程序不存。大数据放数据文件或 `db/v1`。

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

全部在 `fuyu_plugin::view` 里。颜色和字号只写语气 `Tone`（`Plain` `Dim` `Accent` `Good` `Warn` `Danger` `Info`）和档位 `Size`（`None` `Xs` `S` `M` `L` `Xl`）。

**`column` 和 `row` 里放不同种类的节点时**，第一个写 `Node::from(…)`，后面的写 `.into()`，否则编不过。同一种的直接放。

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
- 带链接、加粗混排用 `Text::rich([Span::new("看"), Span::new("这里").link("https://…")])`。
- 图标名是 [Lucide](https://lucide.dev/icons/) 的名字。写错了不报错，只是画不出来。

### 整块没内容

```rust
empty("还没有记录").hint("点下面加一条").action(button("加一条").on(Act::Add))
empty("正在加载").kind(EmptyKind::Loading)
empty("没取到").kind(EmptyKind::Failed)
```

### 按钮

```rust
button("保存").primary().on(Act::Save)
button("删掉").danger().confirm("确定删掉？").on(Act::Remove(id))
button("刷新").icon("refresh-cw").busy(self.loading).disabled(false).on(Act::Refresh)
Button::icon_only("x", "删除").on(Act::Remove(id))
```

只有图标的按钮必须给名字（第二个参数），它是读屏名字和悬停提示。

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

- `input` 的两个参数是 `key`（同一棵树里唯一）和读屏名字。`.submit()` 按回车交；`.on()` 停手 300 毫秒交一次，`.send(SendWhen::Every)` 每个字都交。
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

动作里 `cx.row()` 是改的那一行的 `key`，`cx.value()` 是新值。`Control` 还有 `Slider`、`Choice`、`Multi`、`Select`、`Text`、`List`、`Status`、`Button`。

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
- 一行有：`.lead`（左边一块）、标题、`.meta`（第二行）、`.extra`（第三行）、`.trail`（右边）、`.button`（移上去才出现）、`.on`（点整行）。
- 分组用 `.group(组 id, 标题, 行数)`，各组行数加起来等于总行数。
- 行多时只报总数：`list("log", self.log.len() as u32)`，再实现 `rows`，一次最多 60 行。只有行变了可以 `cx.rows_changed(&surface, "log")`。
- `.selection(Selection::Multi, Act::Picked)` 多选（`Selection::Single` 是单选）。选中一变就发这个动作，`cx.value()` 是选中的行 id 数组。
- `.sorts(Act::Moved)` 能在组里拖动排序。放下时 `cx.row()` 是拖的行，`cx.value()` 是现在排在它前面那一行的 id，排到组尾是 `null`。顺序要自己存，下次按新顺序给。
- `.digits(0)` 按 1–9 直接按行，参数是“1”对应第几行（从 0 起）。

### 数字和进度

```rust
metric(self.count).unit("次").caption("今天")
Metric::of(Figure::Time(Clock::Countdown(until)))
progress("进度", Amount::Value(0.4))
progress("专注", Amount::Span { from, until }).ring().center(Figure::Time(Clock::Countdown(until)))
```

`Amount::Value` 是 0 到 1；`Span` 从一个时刻走到另一个，主程序自己走。

### 画不出来的情况

超过任何一条，整棵树不画（测试里直接失败）：500 个节点、12 层、同一棵树里列表或输入框 id 重复、同一组选项或行或标签 id 重复、列表的行里又放列表、能点的东西没有名字。树写成 JSON 最多 256 KB，列表最多 10 万行。

## 5. 放在哪：页、收起条、横幅

清单的 `points` 里写插件往哪放东西，每条要有 `kind`、`id`、`title = { zh, en }`。**没写进 `points` 的放不上去。**

```toml
points = [
  { kind = "island.page/v2", id = "main", title = { zh = "喝水", en = "Water" }, height = 360 },
  { kind = "island.collapsed/v2", id = "cups", title = { zh = "杯数", en = "Cups" } },
  { kind = "island.banner/v2", id = "remind", title = { zh = "喝水提醒", en = "Drink reminder" } },
]
```

现在主程序画得出来的就这三种：

| 接入点 | 怎么放 | 每个插件最多 |
|---|---|---|
| `island.page/v2` | `view` 返回内容。`height` 是默认高度 | 2 页 |
| `island.collapsed/v2` | `cx.trail(id, &Trail { … })` | 2 项 |
| `island.banner/v2` | `cx.banner(id, &Banner { … })` | 不限 |

超过上限的包能打出来、测试能过，但浮屿装不上。

有两页时，`view` 里看 `surface.id` 分开画。

### 收起条项目

```rust
let trail = Trail {
    icon: Some(IconSource::Name("glass-water".into())),
    text: format!("{}", self.cups),
    name: cx.t("bar.name").to_owned(),
    level: Level::Ambient,
    ..Trail::default()
};
cx.trail("cups", &trail);
```

- `name` 是读屏名字和悬停提示，要写。
- 能显示 `text`、`time: Some(Clock)`、`progress: Some(Amount)`、`tone`、`side`。
- `level`：`Ambient`（天气一类）、`Active`（正在进行，默认）、`Urgent`（等用户处理）。
- `on` 空着时点它打开插件的第一页；填 `Action::of(&Act::X)` 就交回这个动作。
- 要撤掉用 `cx.hide_trail(id)`。

### 横幅

```rust
let banner = Banner {
    title: cx.t("remind.title").to_owned(),
    body: cx.t("remind.body").to_owned(),
    icon: Some(IconSource::Name("glass-water".into())),
    buttons: vec![button(cx.t("remind.done")).on(Act::Drank)],
    ttl_ms: 8_000,
    ..Banner::default()
};
cx.banner("remind", &banner);
```

- 同一个 `id` 再放一次就是改它。`ttl_ms` 是多久后自己收走，0 用默认。用户点了按钮要撤掉就调 `cx.hide_banner(id)`。
- `content: Some(Box::new(节点))` 可以放一根滑条或进度条；要更新内容就重新 `cx.banner`。
- 点横幅本身（`on` 字段）主程序还没接，要让用户点就放按钮。

## 6. 命令和快捷键

```toml
commands = [
  { id = "drink", title = { zh = "记一杯", en = "Log a cup" }, key = "Ctrl+Alt+D" },
]
```

```rust
fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
    if command == "drink" {
        cx.post(Act::Drank);
    }
}
```

`key` 是默认的全局快捷键，用户能改。除了功能键、`PrintScreen`、`Pause`，必须带修饰键。两个插件要同一个键时归先装的。

现在按快捷键只会调 `command`，**不会**打开岛或某一页。

## 7. 保存数据和设置

### 状态

见第 3 节：放进结构体字段就行。

### 数据文件

`std::fs` 里写**相对路径**，读写的就是插件自己的数据目录：`std::fs::write("notes.txt", text)`。测试跑在普通电脑上，相对路径会落在插件源码文件夹里，所以把读写和计算分开，测试只测计算。

系统服务给你的完整路径要用 `std::fs` 打开时，先过一遍 `fuyu_plugin::file_path(&path)`。

### 设置

写在清单里，浮屿据此画设置页，插件只读：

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
let goal: u32 = env.setting("goal");
let sound: bool = cx.setting("sound");
let unit: String = env.setting("unit");
```

- 没有这个键、类型对不上时，读到的是类型的默认值（`false`、`0`、空串），不报错。
- 能改的 `kind`：`toggle`、`number`、`slider`（要写 `min`、`max`）、`choice`、`multi`、`select`、`text`、`list`。其余种类（`password`、`time`、`hotkey` 等）能写进清单，设置页上暂时改不了。
- 可以写 `help = { zh, en }`、`min`、`max`、`systems = ["windows"]`。
- 改了之后调 `settings_changed`；看得见的页自动重画。

## 8. 时间和定时

时间用 `cx.now_ms()`，算几点几号用 `cx.local_ms()`（都是 `u64` 毫秒）。别用 `SystemTime::now()`（测试没法拨）和 `chrono::Local`（沙箱里是 UTC）。

页面上走的倒计时用 `time_text`，不需要定时器。要在某个时刻做事，用 `timer/v1`，它在系统服务里：

```toml
fuyu-system-base = { path = "<sdk>/system/base" }
```

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{Due, Every, TimerV1};

fn start(&mut self, cx: &mut Cx<Act>) {
    cx.watch(TimerV1::due(), (), Act::Due);
    let timer = cx.service::<TimerV1>();
    let every = Every { id: "tick".into(), millis: 30 * 60_000 };
    cx.send(async move { timer.every(Caller::default(), every).await });
}
```

```rust
Act::Due(due) if due.id == "tick" => self.refresh(cx),
```

| 方法 | 参数 | 说明 |
|---|---|---|
| `every` | `Every { id, millis }` | 大约每隔这么久，最少 1000 毫秒。不保存，每次 `start` 重新登记 |
| `after` | `After { id, millis, notice: None }` | 过这么久响一次，浮屿重启后还在 |
| `at` | `At { id, at_ms, notice: None }` | 到某个时刻响一次 |
| `cancel` | `Cancel { id }` | 撤掉，返回有没有这一条 |

- 同一个 `id` 再登记就是换掉。
- 到点来一个 `due` 事件，`due.id` 是登记时的 id。插件没在跑时会被叫起来。
- `Due` 可以放进普通的动作变体：`#[serde(skip)] Due(Due)`。
- `notice`（让主程序替你弹和响）现在还没有地方显示，要提醒就在收到 `due` 时自己放横幅。

## 9. 系统服务

用法都一样：

1. 在 `[dependencies]` 加对应的包：`fuyu-system-<组> = { path = "<sdk>/system/<组>" }`。
2. `let service = cx.service::<某某V1>();`
3. 调方法的第一个参数固定是 `Caller::default()`。用 `cx.run`（要结果）或 `cx.send`（不要结果）跑。任务是 `async move`，要用到的数据先拷出来，不能借 `self`。
4. 订阅在 `start` 里写 `cx.watch(某某V1::信号(), (), Act::某个)`。

调用失败是 `Failure { code, message }`。一次调用最多 30 秒。

| 服务 | 组 | 契约 | 方法 | 订阅 | 测试里的假实现 |
|---|---|---|---|---|---|
| 定时 | `base`（模块 `timer`） | `TimerV1` | `at` `after` `every` `cancel` `now` | `due` `clock` | `FakeTimer` |
| 联网 | `net`（`net`） | `NetV1` | `request` | — | `FakeNet` |
| SQLite | `data`（`db`） | `DbV1` | `open` `execute` `transaction` `query` `close` | `changed`（参数 `Watch { db }`） | `FakeDb` |
| 打开网址和文件 | `integration`（`shell`） | `ShellIntegrationV1` | `open` `hide_system_osd` | — | `FakeShellIntegration` |
| 音量和声音 | `sound`（`audio`） | `AudioV1` | `play` `stop` `volume` `set_volume` `mute` | `volume` | `FakeAudio` |
| 显示器和亮度 | `capture`（`screen`） | `ScreenV1` | `displays` `brightness` `set_brightness` | `displays` `brightness` | `FakeScreen` |
| 摄像头麦克风、大写键 | `machine`（`device`） | `DeviceV1` | `in_use` `caps_lock` `num_lock` `set_caps_lock` | `in_use` `caps_lock` `num_lock` | `FakeDevice` |
| 睡眠和锁屏 | `machine`（`power`） | `PowerV1` | `is_locked` | `sleep` `wake` `lock` `unlock` | `FakePower` |
| 焦点控件 | `desktop`（`accessibility`） | `AccessibilityV1` | `focused` | `focused` | `FakeAccessibility` |
| 前台程序 | `desktop`（`apps`） | `AppsV1` | `front` | `front` | `FakeApps` |
| 全局快捷键 | `input`（`hotkey`） | `HotkeyV1` | `register` `unregister` `conflicts` 等 | `pressed` `released` `recorded` | `FakeHotkey` |

导入路径是 `fuyu_system_<组>::<模块>::…`，例如 `fuyu_system_integration::shell::{Open, ShellIntegrationV1}`。每个方法的参数结构在 `<sdk>/system/<组>/src/<模块>.rs`，带注释。
打开网址：

```rust
let shell = cx.service::<ShellIntegrationV1>();
cx.send(async move { shell.open(Caller::default(), Open { target: url }).await });
```

数据库：`open` 的 `path` 相对数据目录（或 `:memory:`），返回句柄 `db`，后面的调用都带它；绝对路径只能只读打开。

## 10. 联网

```toml
fuyu-system-net = { path = "<sdk>/system/net" }
```

`net/v1` 只有一个分段返回的方法 `request`：先来一段 `Head`（状态码、响应头），再是若干 `Text`，最后 `End`。用 `collect` 收齐：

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
    let due = Due { id: "tick".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    assert_eq!(fake.emit(TimerV1::due(), &due), 1);
    assert!(fake.texts(&page).contains(&"42".to_owned()));
    assert_eq!(net.asked().len(), 1);
}
```

- 一定写 `.manifest(CARGO)`：它按清单给设置默认值，并检查往没声明的接入点放东西。
- 启动前可以接：`.locale("en")`、`.system("macos")`、`.setting("goal", 5)`、`.state(json)`、`.at(毫秒)`、`.serve::<契约>(假实现)`。默认中文、`windows`。
- 时间是固定的，`fake.pass(毫秒)` 往后拨。定时器不会自己响，要 `fake.emit(TimerV1::due(), &due)`。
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
| 输入框打字并回车 | `submit(&page, key, "字")` |
| 改表单一行 | `fill(&page, 行的 key, 值)` |
| 命令 | `command("drink")` |
| 页面显示、隐藏 | `show(&page)`、`hide(&page)` |

下拉、单选多选、标签条、横幅按钮、收起条点击没有专门的方法，直接发动作：

```rust
use fuyu_plugin::api::UserAct;
use fuyu_plugin::view::Action;

fake.act(&page, UserAct { action: Action::of(&Act::Tab), value: Some("done".into()), ..UserAct::default() });

let banner = fake.banner("remind").expect("banner");
let pressed = UserAct { action: banner.buttons[0].on.clone(), ..UserAct::default() };
fake.act(&Surface::new(Point::Banner, "remind"), pressed);
```

（`Act` 要 `pub`；`Point` 在 `fuyu_plugin` 里。）

读结果：`fake.plugin()`（状态）、`fake.texts(&page)`、`fake.render(&page)`、`fake.row_texts(&page, 列表 id, 0, 60)`、`fake.trail(id)`、`fake.banner(id)`、`fake.saved()`、`fake.take_edits()`、`fake.stop()`（返回存下的状态，可以喂给下一个 `.state()` 模拟重启）。

`texts` 收的是文字、按钮、行标题、开关、滑条名、输入框的值、区块标题、空状态、大数字、文字角标；`time_text`、标签名、表单行标题不在里面。

测试里用 `json!` 的话，在 `[dev-dependencies]` 加 `serde_json = "1"`。

## 13. 清单

`[package.metadata.fuyu]` 里：

| 键 | 内容 |
|---|---|
| `id` | `@作者/名字`，必填 |
| `title`、`summary` | `{ zh, en }`，必填 |
| `icon` | 图标文件，例如 `assets/icon.svg`，必填 |
| `categories` | 至少一个，例如 `["tools"]` |
| `keywords` | 搜索词 |
| `systems` | 只支持一个系统时写 `["windows"]` 或 `["macos"]` |
| `memory_mb` | 内存上限，默认 64 |
| `points`、`commands`、`settings` | 见上面各节 |

版本、许可、仓库地址取 `[package]` 的 `version`、`license`、`repository`。

**拼错的键名不报错，直接被忽略。** 写了没效果时先对一遍键名。

包里只带 `plugin.wasm`、生成的 `plugin.toml`、`assets/` 整个文件夹、`README.md`、`CHANGELOG.md`、`LICENSE`。

## 14. 大小

`plugin build` 打印的 `plugin.wasm` 字节数：超过 600 KB（614400）该想办法减，1 MB 是硬上限。命令行本身不拦，浮屿仓库的检查按这两个数拦。

模板远在线下。变大多半是新加了依赖：正则、时间库、图片处理这类最占地方，能用系统服务或手写几行的就别引。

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
| `no wasm; add the cdylib crate type` | `[lib]` 的 `crate-type` 被删了 |

### 测试

| 看到 | 原因和办法 |
|---|---|
| `没有按钮 X`、`没有开关 X` | 字对不上：默认是中文，看 `text/zh.toml`；或按钮此时没画出来 |
| `按钮 X 现在点不了` | 它 `disabled` 或 `busy`，多半是请求还没回来 |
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

- 开发包还没发到 crates.io。
- `plugin dev` 只重编并打出错误。它的 `--app <主程序>` 用来把新包交给正在跑的浮屿，主程序那头还没接。
- 桌面组件、页头、独立窗口、托盘、侧边翼、引导页、插件自己画的设置页等接入点：清单能写，主程序还不画。
- 命令不能打开岛或某一页，也拿不到选中的文字；没有命令列表。
- 绑活数据（滑条的 `bind`、`Figure::Live`、`Amount::Live`）。
- 定时器的 `notice`。
- 设置页上改密码、颜色、文件、文件夹、快捷键、时间、日期；要让用户给令牌，只能自己在页上放输入框、存进状态。
- 插件改设置。
- 剪贴板、通知、运行程序、选文件、系统钥匙串这些系统服务（主程序还没提供）。
- 插件之间互相调用的公开契约。
