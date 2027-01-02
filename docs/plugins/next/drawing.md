# 画界面的四种办法

插件的界面有四种画法。区别在于**谁来画**，这决定了能放在哪、有多自由、多占多少内存。一个插件可以混着用：岛上用组件，自己的窗口用网页。

**拿不准就用组件。** 它哪里都能放，深浅色、键盘和读屏都现成，也几乎不多占内存。

## 先选一种

| 想做的 | 用哪种 |
|---|---|
| 收起条上报一个数，弹一句提醒 | [填内容](#填内容) |
| 让用户改几个选项 | [填内容](#填内容)：在清单里写设置项 |
| 一页列表、表单、图表、对话 | [组件](#用组件搭) |
| 同上，但要自己的颜色、渐变、进场动画 | [组件，加自己的样式](#自己的颜色和动效) |
| 示意图、棋盘、仪表盘这类按坐标画的 | [组件里的画布](#按坐标画) |
| 一扇自己的窗口，布局和交互都要自己定，又在意内存 | [原生页面](#原生页面) |
| 富文本编辑器、现成的网页组件库 | [网页窗口](#网页窗口) |

## 四种办法差在哪

| | 填内容 | 组件 | 原生页面 | 网页窗口 |
|---|---|---|---|---|
| 你给什么 | 文字、图标、按钮 | 一棵组件树 | TSX 页面 | HTML、CSS、JS |
| 谁来画 | 浮屿 | 浮屿 | 单独的小程序，用系统控件 | 系统自带的网页控件 |
| 排版 | 浮屿定 | 你搭，浮屿算大小 | 你定 | 你定 |
| 能放在哪 | 收起条、横幅等 | 几乎所有位置 | 只有普通窗口 | 只有普通窗口 |
| 开着多占内存 | 几乎没有 | 几乎没有 | Mac 约 27 MB，Windows 约 69 MB | Mac 约 52 MB，Windows 约 165 MB |
| 深浅色和强调色 | 自动 | 自动 | 用颜色类名就自动 | 用 CSS 变量就自动 |
| 键盘和读屏 | 自动 | 自动 | 控件自动，名字要写 | 自己写好语义标签 |
| 现在能用吗 | 能 | 能 | 试用，Fuyu Next 0.1.5 起 | 能，Fuyu Next 0.1.4 起 |

内存是一页普通列表的实测值，关掉窗口就还给系统。页面越复杂占得越多。

## 哪里能用哪种

| 位置 | 填内容 | 组件 | 原生页面 | 网页窗口 |
|---|---|---|---|---|
| 收起条、岛下浮条、悬停卡 | ✓ | | | |
| 横幅 | ✓ | 能放一个，例如进度条 | | |
| 侧边翼按钮、菜单项 | ✓ | | | |
| 设置页 | ✓ | ✓ 自画设置块 | | |
| 岛上的页、页头按钮、收起条正中 | | ✓ | | |
| 首页和桌面组件、托盘卡、引导步骤 | | ✓ | | |
| 弹窗、小窗、侧预览、任务栏小条 | | ✓ | | |
| 普通窗口 | | ✓ | ✓ | ✓ |

每个位置的名字、上限和写法见[把内容放在哪](https://fuyu.tix.xin/zh/docs/next/rust/places/)。

## 填内容

给一段文字、一个图标、几个按钮，浮屿按那个位置的样子排好。适合一句话能说完的事。

<!-- only:rust -->
**Rust**

```rust
cx.trail("cups", &Trail::new().with_text("3 杯".into()).with_name("今天喝水".into()));
cx.banner(
    "remind",
    &Banner::new()
        .with_title("该喝水了".into())
        .with_buttons(vec![button("喝了").on(Act::Drank)]),
);
```
<!-- /only -->

<!-- only:node -->
**Node**

```ts
cx.trail('cups', { text: '3 杯', name: '今天喝水' })
cx.banner('remind', {
  title: '该喝水了',
  buttons: [{ label: '喝了', on: view.action('drank') }]
})
```
<!-- /only -->

- 放上去以后归浮屿管，插件睡着了它还在。同一个 id 再放一次就是改它。
- 能写哪些字段，见[放上去的内容](https://fuyu.tix.xin/zh/docs/next/rust/ref-view/#放上去的内容)。
- 设置项写在清单里，连代码都不用：见[插件设置](https://fuyu.tix.xin/zh/docs/next/rust/settings/)。

## 用组件搭

`view` 返回一棵组件树，浮屿来画。状态变了浮屿会再要一次，你不用管哪里变了。现成的组件有 36 种，从按钮、表单到几万行的列表、图表和对话。

<!-- only:rust -->
**Rust**

```rust
fn view(&self, _surface: &Surface, _env: &Env) -> Node {
    column([
        Node::from(metric(self.cups).unit("杯").caption("今天")),
        progress("今天的进度", Amount::Value(f64::from(self.cups) / 8.0)).into(),
        button("喝了一杯").primary().on(Act::Drank).into(),
    ])
    .into()
}
```
<!-- /only -->

<!-- only:node -->
**Node**

```ts
view(state) {
  return view.column([
    view.metric({
      value: { text: String(state.cups) },
      unit: '杯',
      caption: '今天'
    }),
    view.progress({ name: '今天的进度', amount: { value: state.cups / 8 } }),
    view.button('喝了一杯', 'drank', { style: 'primary' })
  ])
}
```
<!-- /only -->

- 从[排版、文字和按钮](https://fuyu.tix.xin/zh/docs/next/rust/view/)看起，全部组件和字段在[界面组件](https://fuyu.tix.xin/zh/docs/next/rust/ref-view/)。
- 大小由浮屿算，窄窗口和大字号都不会乱，所以不能指定坐标。
- 一棵树最多 500 个组件、12 层、256 KB，超了整页不画。长列表只报总数，行按需来取。

### 自己的颜色和动效

还是组件，只是多说一句怎么画：自己的颜色、渐变底、整页配色、进场和离场。不多占内存。用户能在设置里关掉插件的配色，所以语气照样要写。见[自己的颜色和动效](https://fuyu.tix.xin/zh/docs/next/rust/style/)。

### 按坐标画

`canvas` 是唯一给坐标的组件：画线、形状、字和图片，能点能拖，最多 512 条指令。见[画布](https://fuyu.tix.xin/zh/docs/next/rust/view-media/#画布)。

## 原生页面

页面用 TSX 写，由一个单独的小程序换成系统控件画出来，不带浏览器。布局和交互全归你，内存大约是网页的一半。

```tsx
mount(() => (
  <View class="bg-background" style={{ flex: 1, padding: 20 }}>
    <Text class="text-foreground">{fuyu.look.language === 'zh' ? '你好' : 'Hello'}</Text>
  </View>
))
```

- **还在试用。** 只有官方插件和用开发者模式加载的插件能用，且目前支持 Windows x64 和 Apple 芯片 Mac；从市场或 `.fuyu` 文件安装的第三方插件以及其他系统，都会退回画 `view`。
- 用户第一次打开时，浮屿会下载一个小程序（Mac 约 8 MB，Windows 约 13 MB），只下这一次。带 `page_by_choice` 的窗口离线下载失败时，可在窗内直接点「改用普通界面」退回 `view`。
- 用不了现成的网页库，也没有富文本编辑器。

写法见[用原生页面画窗口](https://fuyu.tix.xin/zh/docs/next/rust/native-page/)。

## 网页窗口

一扇普通窗口直接显示包里的 HTML，React、Vue、编辑器库都能用。代价是内存，所以只在前面几种做不出来时用。

```html
<button onclick="fuyu.send({ add: '买牛奶' })">贴上</button>
```

- 页面不能联网，也读不了文件。要的数据由插件取来，再发给页面。
- 关掉窗口页面就没了，要留的东西发给插件存。

写法见[用网页画窗口](https://fuyu.tix.xin/zh/docs/next/rust/web-page/)。

## 一扇窗口给两套界面

网页和原生页面都能和组件那套并存：清单里加 `page_by_choice`，默认画你的 `view`，用户在插件设置里打开才换。两套共用插件里的同一份数据。用户不想多占内存时，就有得选。

## 用到的接口

<!-- only:rust -->
**Rust**

| 办法 | 清单里写 | 代码里用 | 完整说明 |
|---|---|---|---|
| 填内容 | `points` 里的那个位置、`commands`（菜单项）或 `settings`（设置项） | `cx.trail`、`cx.banner`、`cx.hover`、`cx.put_line`、`cx.wing_action` | [把内容放在哪](https://fuyu.tix.xin/zh/docs/next/rust/places/) |
| 组件 | `points` 里的那个位置 | `Plugin::view`，`fuyu_plugin::view` 里的组件 | [界面组件](https://fuyu.tix.xin/zh/docs/next/rust/ref-view/) |
| 原生页面 | 窗口上写 `native_page` | 页面里的 `fuyu`，插件里的 `IslandV1` | [用原生页面画窗口](https://fuyu.tix.xin/zh/docs/next/rust/native-page/) |
| 网页窗口 | 窗口上写 `page` | 页面里的 `window.fuyu`，插件里的 `IslandV1` | [用网页画窗口](https://fuyu.tix.xin/zh/docs/next/rust/web-page/) |
<!-- /only -->

<!-- only:node -->
**Node**

| 办法 | 清单里写 | 代码里用 | 完整说明 |
|---|---|---|---|
| 填内容 | `points` 里的那个位置、`commands`（菜单项）或 `settings`（设置项） | `cx.trail`、`cx.banner`、`cx.hover`、`cx.line`、`cx.wingAction` | [把内容放在哪](https://fuyu.tix.xin/zh/docs/next/rust/places/) |
| 组件 | `points` 里的那个位置 | 插件的 `view`，开发包的 `view.*` | [界面组件](https://fuyu.tix.xin/zh/docs/next/rust/ref-view/) |
| 原生页面 | 窗口上写 `native_page` | 页面里的 `fuyu`，插件里的 `IslandV1` | [用原生页面画窗口](https://fuyu.tix.xin/zh/docs/next/rust/native-page/) |
| 网页窗口 | 窗口上写 `page` | 页面里的 `window.fuyu`，插件里的 `IslandV1` | [用网页画窗口](https://fuyu.tix.xin/zh/docs/next/rust/web-page/) |
<!-- /only -->
