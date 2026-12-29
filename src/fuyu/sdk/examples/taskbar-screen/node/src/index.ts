import { definePlugin, IslandV1, points, ScreenV1, surface, view } from '@fuyu-app/plugin'

type State = { ids: string; error: string }
type Act = 'list' | 'open' | 'panel' | 'hide' | 'show' | 'close' | { ids: string } | { error: string }

function failed(error: unknown): Act {
  return { error: error && typeof error === 'object' && 'code' in error ? String(error.code) : 'unknown' }
}

export default definePlugin<State, Act>({
  initial: () => ({ ids: '', error: '' }),
  view(state, surface, env) {
    if (surface.id === 'strip') {
      const { dark, width, height } = env.frame
      const look = env.text(dark ? 'dark' : 'light')
      return view.button(`${env.text('panel')} · ${look} ${width}×${height}`, 'panel')
    }
    return view.column([
      view.button(env.text('list'), 'list'),
      view.button(env.text('open'), 'open'),
      view.row([view.button(env.text('hide'), 'hide'), view.button(env.text('show'), 'show')]),
      view.button(env.text('close'), 'close'),
      ...(state.ids ? [view.text(state.ids, { selectable: true })] : []),
      ...(state.error ? [view.text(`${env.text('failed')} · ${state.error}`)] : [])
    ])
  },
  settingsChanged(_, cx) {
    if (cx.env.isVisible(surface(points.Window, 'strip'))) {
      cx.run(cx.service(IslandV1).update_window({ id: 'strip' }), () => undefined, failed)
    }
  },
  act(state, action, cx) {
    state.error = ''
    if (typeof action === 'object') {
      Object.assign(state, action)
      return
    }
    if (action === 'list') {
      cx.run(cx.service(ScreenV1).displays(), list => ({
        ids: list.displays.map(d => d.id).join('\n')
      }), failed)
      return
    }
    const island = cx.service(IslandV1)
    if (action === 'open' || action === 'panel') {
      cx.run(island.open_window({ window: action === 'panel' ? 'panel' : 'strip' }), () => undefined, failed)
    } else if (action === 'close') {
      cx.run(island.close_window({ window: 'strip' }), () => undefined, failed)
    } else {
      const visible = action === 'show'
      const change = island.update_window({ id: 'strip', visible }).catch(error => {
        if (error?.code !== 'unsupported') throw error
        return visible ? island.open_window({ window: 'strip' }) : island.close_window({ window: 'strip' })
      })
      cx.run(change, () => undefined, failed)
    }
  }
})
