# 时间和定时

页面上走的倒计时和时钟用 `view.timeText`，浮屿自己走字，不需要定时器。到点要做事才用 `timer/v1`。

```ts
import { TimerV1 } from '@fuyu-app/plugin'

start(state, cx) {
  const timer = cx.service(TimerV1)
  cx.onDispose(cx.watch(TimerV1.events.due, null, due => due.id === 'drink' ? 'remind' : undefined))
  cx.run(timer.ensure({ id: 'drink', millis: 3_600_000n }), () => undefined)
}
```

| 方法 | 做什么 |
|---|---|
| `after({ id, millis })` | 过这么久响一次，浮屿重启后还在 |
| `ensure({ id, millis })` | 和 `after` 一样，但这个 `id` 还在就不动 |
| `at({ id, atMs })` | 到某个时刻响一次，重启后还在 |
| `every({ id, millis })` | 每隔这么久响一次，最少 1 秒，重启后要重新登记 |
| `cancel({ id })` | 撤掉 |
| `now()` | 当前时刻和时区 |

- 时刻和时长都是 `bigint` 毫秒。
- 同一个 `id` 再登记就是换掉。一个插件最多 256 个。
- 到点来一个 `due` 事件，插件没在跑也会被叫起来。电脑睡过了，醒来补响一次。
- 加上 `notice: { title, body }`，浮屿会到点替你弹提醒，插件不用在跑。
- `cx.env.time()` 取当前时间：`unixMs` 记时刻，`localMs` 只用来算当地日期。
