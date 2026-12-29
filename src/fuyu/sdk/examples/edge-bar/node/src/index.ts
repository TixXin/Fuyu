import { definePlugin, IslandV1, view } from '@fuyu-app/plugin'

type Counter = { count: number }
type Act = 'add' | 'undo' | 'reset' | 'close'

export default definePlugin<Counter, Act>({
  initial: () => ({ count: 0 }),
  act(state, act, cx) {
    switch (act) {
      case 'add':
        state.count = Math.min(state.count + 1, 999)
        break
      case 'undo':
        state.count = Math.max(state.count - 1, 0)
        break
      case 'reset':
        state.count = 0
        break
      case 'close':
        if (cx.surface) {
          cx.run(cx.service(IslandV1).close_window({ window: cx.surface.id }), () => undefined)
        }
        break
    }
  },
  view({ count }, _surface, env) {
    const { width, height } = env.frame
    const close = view.button(env.text('close'), 'close', { style: 'ghost' })
    if (Math.max(width, height) < 288) return close
    const items = [
      view.text(String(count), { bold: true }),
      view.button(env.text('add'), 'add', { style: 'primary', disabled: count >= 999 }),
      view.button(env.text('undo'), 'undo', { disabled: count === 0 }),
      view.button(env.text('reset'), 'reset', { style: 'ghost' }),
      close
    ]
    return height > width
      ? view.column(items, { align: 'center', padded: true })
      : view.row(items, { align: 'between', padded: true })
  }
})
