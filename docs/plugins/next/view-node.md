# 排版、文字和按钮

`view` 返回一棵组件树。`view.column` 竖着排，`view.row` 横着排，里面放别的组件。这一页讲最常用的，全部字段查[界面组件](https://fuyu.tix.xin/zh/docs/next/node/ref-view/)。

## 排版

```ts
view.column([
  view.text('标题', { size: 'l', bold: true }),
  view.row([view.text('左边', { grow: true }), view.button('右边', 'go')])
], { gap: 'm', padded: true })
```

| 字段 | 作用 |
|---|---|
| `gap` | 里面的间距，用档位：`none`、`xs`、`s`、`m`、`l`、`xl` |
| `padded`、`fill` | 留边距；铺底，`card` 是卡片，`sunken` 是凹下去 |
| `align` | 对齐：`start`、`center`、`end`、`between`（两头对齐） |
| `grow`、`wrap` | 占满剩下的地方；放不下就换行 |
| `narrow` | 宽度小于这个数时，横排改竖排 |
| `title`、`open` | 标题；写了 `open` 就能折叠，这时要有 `key` |
| `on`、`name` | 整块能点，`name` 给读屏用 |

## 文字和时间

```ts
view.text('三条未读', { tone: 'dim', size: 's', lines: 2 })
view.text({
  spans: [{ text: '看' }, { text: '这里', link: 'https://example.com' }]
})
view.timeText({ clock: { countdown: BigInt(Date.now() + 60_000) } })
```

- 颜色先写语气 `tone`：`dim`、`accent`、`good`、`warn`、`danger`、`info`。换主题时它会跟着变。自己的颜色见[自己的颜色和动效](style-node.md)。
- 会走的时间用 `timeText`，浮屿自己走字，插件不用每秒醒。几点几分跟着系统的 12 或 24 小时制。

## 图标、角标和空状态

```ts
view.icon({ source: { name: 'timer' }, tone: 'accent' })
view.badge({ kind: { count: 12 }, tone: 'warn' })
view.empty({ kind: 'nothing', title: '还没有记录', hint: '点下面加一条' })
```

- 图标名来自 [Lucide](https://lucide.dev/icons/)。写错不报错，只是画不出来。
- 包里的图写 `{ asset: 'assets/logo.svg' }`，单色 SVG 跟着文字颜色走。
- 正在加载用 `kind: 'loading'`，没取到用 `failed`。

## 按钮和动作

```ts
view.button('保存', 'save', { style: 'primary' })
view.button('删掉', { remove: 3 }, { tone: 'danger', confirm: '确定删掉？' })
view.button('刷新', 'refresh', { icon: { name: 'refresh-cw' }, busy: true })
```

- 第二个参数是动作，点了原样交给 `act`。能转成 JSON 的都行，要带编号就写成对象。
- 别的组件的 `on` 要包一层：`on: view.action('pick')`。
- `confirm` 让按钮点两次才执行，4 秒内不点就还原。
- 只有图标的按钮要写 `name`，它是读屏名字，也是悬停提示。

## 菜单、弹层和提示条

```ts
view.menu({
  name: '更多',
  groups: [{ items: [{ id: 'copy', label: '复制', on: view.action('copy') }] }]
})
view.popover({
  name: '说明',
  trigger: view.icon({ source: { name: 'info' } }),
  content: view.text('每天零点清零')
})
view.toast({ id: 'gone', text: '删掉了', on_undo: view.action('undo') })
```

`popover` 默认点开，写 `how: 'hover'` 改成悬停。提示条放在界面树里就会出现，`seconds` 到了自己消失。

## 画不出来时

超过任何一条，整页都不画，用假主程序测试时会直接失败：

- 500 个组件、12 层、写成 JSON 256 KB。
- 同一棵树里，列表、对话、输入框的 id 或 key 重复。
- 能点的东西没有名字。
- 列表行里又放列表、表格、对话或时间线。
