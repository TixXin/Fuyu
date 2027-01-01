# 自己的颜色和动效

默认跟着浮屿的主题走。想要自己的样子，在组件上多填几个字段，仍由浮屿来画，不多占内存。

## 一处颜色

```ts
view.text('工作', { color: view.color('#e04f9b') })
view.badge({ kind: { text: '录制中' }, color: view.color('#b3261e', '#ff6b6b') })
```

- 第二个颜色是深色外观用的，不写就两种共用。
- 文字、图标、角标、数字、进度和图表的每组数据都能填。和底色太近时浮屿会调深浅，保证看得清。
- 表示好坏的仍然写 `tone`，用户换主题时它会跟着变。

## 整块的底和整页配色

```ts
view.column([view.text('晚安')], {
  backdrop: {
    color: view.color('#1e1b4b'),
    to: view.color('#7c3aed'),
    radius: 'medium'
  }
})
view.column([view.button('开始', 'go')], {
  colors: {
    base: view.color('#fff7ed', '#2b1a10'),
    accent: view.color('#c2410c')
  }
})
```

- `backdrop` 给一块铺纯色或双色渐变，里面的字按它调深浅。
- `colors` 换强调色、底色、文字色，写在最外层就是整页换。只填要换的。
- 横幅、托盘卡、页头和收起条正中和别的插件挨着，只认强调色。
- 有自己的配色，就在清单的 `fuyu` 里写 `"own_look": true`。设置里会多一个开关，用户关掉后按 `tone` 和 `fill` 画，所以这两样照样要写。

## 进场、离场和呼吸

```ts
view.column([view.text('一'), view.text('二')], {
  motion: { enter: { opacity: 0, y: 12 }, stagger: 40 }
})
view.row([view.text('记下了')], {
  key: 'tip',
  motion: { enter: { opacity: 0 }, leave: { opacity: 0, x: 24 } }
})
view.row([view.icon({ source: { name: 'mic' } })], {
  motion: { pulse: { lowest: 0.4, millis: 1600 } }
})
```

- 只有 `view.column` 和 `view.row` 能写，能变的是透明度和位置，不能缩放和旋转。
- 离场要写 `key`。想重播进场，换一个 `key`。
- 一段最长 600 毫秒，延迟加错开最长 400。一页最多 40 块同时动。
- 首页组件、桌面卡片、横幅和托盘卡里，`pulse` 不动。列表的行也不动。
- 用户开了减少动态效果就直接到终点，别把要紧的信息只放在动画里。

## 老版本不认识时

这些字段老的浮屿会忽略，按 `tone` 和 `fill` 画，一般不用管。真要分两种画法，用 `env.supports('color')` 查，能查的有 `color`、`colors`、`backdrop`、`motion`、`canvas-parts`、`waterfall`。
