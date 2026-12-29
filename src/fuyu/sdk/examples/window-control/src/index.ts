import { definePlugin, IslandV1, points, view, type Contracts } from '@fuyu-app/plugin'

const keys = ['open', 'move', 'pass', 'hide', 'show', 'close', 'list'] as const
type Info = Contracts.IslandWindowsWindowInfo
type State = { latest?: Info; list: string }
type Act = typeof keys[number] | { changed: Info } | { list: string }

export default definePlugin<State, Act>({
  initial: () => ({ list: '' }),
  start(state, cx) {
    delete state.latest
    state.list = ''
    const off = cx.watch(IslandV1.events.window_changed, null, changed => ({ changed }))
    cx.onDispose(off)
  },
  view(state, surface, env) {
    if (surface.point === points.Window) return view.text(surface.id)
    const info = state.latest
    const status = info?.closed ? 'closed' : info?.visible ? 'shown' : 'hidden'
    return view.column([
      ...keys.map(key => view.button(env.text(key), key)),
      ...(info ? [view.text(`${info.id} · ${env.text(status)} · ${info.bounds.x}, ${info.bounds.y}`)] : []),
      view.text(`[${state.list}]`)
    ])
  },
  act(state, action, cx) {
    if (typeof action !== 'string') {
      if ('changed' in action) state.latest = action.changed
      else state.list = action.list
      return
    }
    const island = cx.service(IslandV1)
    const id = 'doc#two'
    async function apply() {
      switch (action) {
        case 'open':
          await island.open_window({ window: 'doc' })
          await island.open_window({ window: 'doc', instance: 'two' })
          break
        case 'move':
          await island.update_window({ id, title: cx.env.text('copy'), bounds: { x: 100, y: 100, width: 500, height: 320 } })
          break
        case 'pass': await island.update_window({ id, click_through: true }); break
        case 'hide': await island.update_window({ id, visible: false }); break
        case 'show': await island.update_window({ id, visible: true, click_through: false }); break
        case 'close': await island.close_window({ window: id }); break
        case 'list': break
      }
      return island.windows()
    }
    cx.run(
      apply(),
      all => ({ list: all.map(info => info.id).join(', ') }),
      error => ({ list: String(error instanceof Error && 'code' in error ? error.code : error) })
    )
  }
})
