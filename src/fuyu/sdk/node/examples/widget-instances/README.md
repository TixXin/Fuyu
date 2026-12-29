# 每张卡片自己选温度单位

清单只登记一次 `widget/v2` 和 `unit`。在桌面放两张，再在首页放一张。点左边的「切换单位」，右边和首页保留原来的单位。点「刷新」只向主程序重取这一张的配置。

入口在 [src/index.ts](src/index.ts)。开发机在本目录安装示例依赖后，用 `fuyu plugin build` 打包。下面的代码在本目录用 ESM 运行，使用打包后的中英文文案。

## 两张卡片交错操作

```js
import { points, surface } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import plugin from './target/fuyu/widget-instances/plugin.mjs'

const host = fake(plugin).locale('zh-CN').start()
const left = surface(points.Widget, 'unit', 'desktop/1')
const right = surface(points.Widget, 'unit', 'desktop/2')
const draw = (card, unit, revision) => host.render(card, {
  width: 224, height: 98, dark: false,
  widget: { instance: card.instance, place: 'desktop', size: 'm', config: { unit }, revision }
})

host.show(left)
host.show(right)
draw(left, 'C', 9007199254740993n)
draw(right, 'F', 2n)
host.click(left, '切换单位')
host.click(right, '切换单位')
console.log(host.takeWidgetUpdates())
console.log(host.texts(left), host.texts(right))
draw(left, 'F', 9007199254740994n)
host.hide(left)
host.click(right, '刷新')
console.log(host.takeChanged())
host.stop()
```

第一条请求把左边改成 `F`，第二条把右边改成 `C`。假主程序只记录请求。两张卡仍显示原值，直到示例用 `draw` 模拟主程序发来左边的新帧。关闭左边后，右边仍能刷新。换到首页时把 `place` 改成 `home`，传入首页自己的实例号。

## 读写规则

- `env.frame.widget` 给出 `instance`、`place`、`size`、`config` 和 `revision`。实例号按字符串原样传。版本用 `bigint`，按钮动作里用十进制字符串。主程序省略配置或版本时，分别按空对象和 `0n` 读。
- `cx.updateWidget(instance, revision, patch)` 发出带 `expected_revision` 的请求，返回 `void`。只传要改的键。值可以是文字、布尔值或数字，传 `null` 删键。大编号用十进制字符串保存。配置最多 64 项，合计不超过 64 KiB。
- 点到旧按钮时，示例先对比版本，过期就只刷新。请求发出后也可能过期，主程序会忽略它。没有保存回执，画面以收到的新帧为准。仍显示旧值时，点「刷新」再决定是否重试。
- 旧主程序没给组件帧时，示例只显示升级提示。关闭时 `visible` 还能读到这一份的最后一帧。重开后先等新帧。普通页、命令和 `cx.post` 产生的动作不会拿到上一张卡片的配置。
- `env.isVisible(surface(points.Widget, 'unit'))` 查任意一张是否可见。带实例号就只查那一张。当前组件的回调里，`cx.edit`、`cx.rowsChanged` 和 `cx.redraw` 会给同名同类的目标补上当前实例号。
- 普通动作默认重画所有可见界面。`cx.redraw()` 只重画当前这一份，也可以用 `cx.redraw(surface)` 指定目标。只改列表行且不想重画其他卡片时用 `cx.onlyRowsChanged(surface, list)`。提交补丁后由主程序重画接受修改的那一份。

## 回归用例

[实例用例](test/instances.test.mjs)覆盖交错输入、取行、关闭重开和大编号。[事件用例](test/events.test.mjs)覆盖漏事件、重连和退订。漏事件先调用该订阅的第五个回调，再调用插件的 `eventsMissed`。回调返回的动作在这批消息结束后处理。两处都没有回调时，才报告一次 `gap`。
