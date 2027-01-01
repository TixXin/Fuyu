# 输入、表单和列表

用户改了什么，在 `act` 里从 `cx.value` 读，改的是哪一行从 `cx.row` 读。全部字段查[界面组件](https://fuyu.tix.xin/zh/docs/next/node/ref-view/#输入和选择)。

## 单个控件

```ts
view.toggle({ label: '显示秒', value: true, on: view.action('seconds') })
view.select({
  name: '城市',
  value: 'sh',
  options: [{ id: 'bj', label: '北京' }, { id: 'sh', label: '上海' }],
  on: view.action('city')
})
view.slider({
  name: '音量', min: 0, max: 100, step: 5, value: 40,
  on: view.action('level')
})
view.input({
  key: 'name', name: '名字', placeholder: '回车确定',
  submit: view.action('named')
})
```

| 组件 | `cx.value` 是什么 |
|---|---|
| `toggle` | 布尔值 |
| `choice` | 选中项的 `id` 数组 |
| `select`、`tabs` | 选中那一项的 `id` |
| `slider` | 数字 |
| `input`、`textarea` | 框里的字 |

## 输入框

- `key` 在同一棵树里不能重复，浮屿靠它认出是不是同一个框。
- `submit` 在按回车时交。`on` 在停手 300 毫秒后交，写 `send: 'every'` 每个字都交。
- `value` 只是初值，之后框里的字归浮屿管。要清空用 `cx.edit`：

```ts
if (action === 'named') {
  state.name = String(cx.value ?? '')
  if (cx.surface) cx.edit(cx.surface, 'name', 'clear')
}
```

- `kind` 有 `text`、`password`、`number`、`time`。没有日期选择器，表单里才有。
- 自己校验出的问题，在框下面放一行 `view.text('格式不对', { tone: 'danger' })`。
- 多行的用 `view.textarea`，`fewest` 和 `most` 是最少、最多几行。

## 表单

一行一个设置，控件现成。适合在页里改一组选项：

```ts
view.form({
  sections: [{
    title: '通知',
    rows: [
      { key: 'sound', title: '响一声', control: { toggle: true } },
      {
        key: 'minutes',
        title: '间隔',
        control: { number: { value: 15, min: 1, max: 60, step: 1 } }
      }
    ]
  }],
  on: view.action('form')
})
```

`cx.row` 是改的那一行的 `key`，`cx.value` 是新值。还有日期、颜色、文件、快捷键、星期等控件，见[表单的类型](https://fuyu.tix.xin/zh/docs/next/node/ref-view/#表单-form)。只是插件的设置项，写进清单更省事，见[插件设置](settings-node.md)。

## 列表

几条内容直接把行带上：

```ts
view.list({
  id: 'notes',
  total: 2,
  rows: [
    { id: 'a', title: [{ text: '买牛奶' }], on: view.action({ open: 'a' }) },
    {
      id: 'b',
      title: [{ text: '寄快递' }],
      buttons: [{ label: '删掉', on: view.action({ remove: 'b' }) }]
    }
  ]
})
```

很长的只报总数，看到哪浮屿要到哪，一次最多 60 行：

```ts
view(state) {
  return view.list({ id: 'log', total: state.lines.length })
},
rows(state, _surface, _list, from, to) {
  return state.lines.slice(from, to).map((line, step) => ({
    id: String(from + step),
    title: [{ text: line }]
  }))
}
```

- 行的 `id` 要固定，排序、选中和滚动都靠它。
- 分组写 `groups`，选中写 `selection: 'multi'` 加 `on_pick`，拖动排序写 `sorts: true` 加 `on_sort`。
- 排成宫格写 `cells: { columns: { least: 130 } }`，再写 `look: 'waterfall'` 和 `ratios` 就是瀑布流，见[照片墙](../../../src/fuyu/sdk/node/examples/photo-wall/README.md)。

## 表格、时间线和月历

```ts
view.table({
  id: 'prices',
  columns: [
    { id: 'name', title: '名称' },
    { id: 'price', title: '价格', side: 'end' }
  ],
  rows: [{ id: 'a', cells: [{ text: '苹果' }, { text: '6.5' }] }]
})
view.calendar({
  name: '打卡',
  month: '2027-01',
  notes: [{ day: '2027-01-01', tone: 'good' }],
  on_pick: view.action('day')
})
```

表格最多 1000 行，更多的用列表。点表头排序写 `sorts: true` 加 `on_sort`，排的活由插件做。
