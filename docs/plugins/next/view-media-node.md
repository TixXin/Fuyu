# 图片、图表和画布

数字、图表、长文、对话和按坐标画的东西。全部字段查[界面组件](https://fuyu.tix.xin/zh/docs/next/node/ref-view/#图片和长内容)。

## 图片

```ts
view.image({
  asset: 'assets/cover.png', name: '封面',
  width: 80, ratio: 1, radius: 'pill'
})
view.qr('https://example.com', '扫码打开')
```

- `asset` 有三种写法：包里的 `assets/…`，数据目录里的 `data:…`，内存里的 `blob:编号`。网址图片要先下载。
- `name` 是读屏名字，一定要写。
- 要能缩放拖动用 `view.viewer`。

## 数字和进度

```ts
view.metric({
  value: { text: '6' }, unit: '杯', caption: '今天',
  delta: { text: '+2', tone: 'good' }
})
view.progress({ name: '今天的进度', amount: { value: 0.75 }, style: 'ring' })
```

跟着时间走的进度写 `amount: { span: { from, until } }`，浮屿自己往前走。

## 图表

```ts
view.chart({
  name: '占用',
  kind: 'area',
  low: 0,
  high: 100,
  series: [
    { name: 'CPU', values: [12, 40, 33, 58] },
    { name: '内存', values: [60, 61, 61, 64] }
  ]
})
```

`kind` 有折线 `line`、面积 `area`、柱 `bars`、迷你线 `spark`、按天的格子 `heat`、占比条 `share`。缺的点写 `null`。

## 代码、Markdown 和对话

```ts
view.code({ source: 'let a = 1', language: 'rust', lines: 20 })
view.diff({ before: 'a', after: 'b', name: 'src/lib.rs' })
view.markdown({ source: '**好了**', writing: false })
view.chat({
  id: 'ask',
  name: '问答',
  turns: [{ id: 'q', author: '我', mine: true, blocks: [{ text: '怎么写？' }] }]
})
```

- 还在往后写的内容开 `writing: true`，写了一半的记号也画得像样。
- Markdown 不认 HTML，里面的图片也不会联网。
- 对话一次最多 200 轮。

## 画布

唯一按坐标画的组件，左上角是原点。适合示意图、棋盘和小仪表：

```ts
view.canvas({
  name: '日出',
  width: 300,
  height: 120,
  ops: [
    { kind: 'line', from: [0, 90], to: [300, 90], width: 2, tone: 'dim' },
    { kind: 'circle', center: [150, 80], radius: 20, tone: 'warn' }
  ],
  on: view.action('pick')
})
```

- 每次交完整的一帧，最多 512 条指令。窄窗口里等比缩小。
- 收点击和拖动用 `on`，`cx.value` 里有 `x`、`y` 和 `phase`：点一下是 `click`，拖动依次是 `start`、`drag`、`end`，被打断是 `cancel`。
- 自己的颜色写 `tints: [{ from: 0, until: 1, color: view.color('#6a11cb') }]`，数的是第几条指令，不含 `until`。画布里的颜色不会自动调深浅。
- 要动起来写 `motion` 或 `parts`，由浮屿补中间的帧。插件逐帧重画会很费电。
