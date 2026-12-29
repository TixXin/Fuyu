import { definePlugin, points, view, type Surface } from '@fuyu-app/plugin'

const accented = new WeakSet<object>()

function sample(surface: Surface) {
  return surface.point === points.Settings && surface.id === 'sample' && surface.instance == null
}

export default definePlugin<object, 'toggle'>({
  initial: () => ({}),
  view(state, _surface, env) {
    const caption = env.settings.caption
    const text = typeof caption === 'string' ? caption : ''
    const accent = accented.has(state)
    return view.column([
      view.form({
        on: '',
        sections: [{ rows: [{
          key: 'caption', title: env.text('label'),
          control: { status: { text, tone: accent ? 'accent' : 'plain' } }
        }] }]
      }),
      view.button(env.text(accent ? 'restore' : 'highlight'), 'toggle')
    ])
  },
  act(state, action, cx) {
    const surface = cx.surface
    if (action !== 'toggle' || !surface || !sample(surface) || !cx.env.isVisible(surface)) return
    if (accented.has(state)) accented.delete(state)
    else accented.add(state)
    cx.redraw(surface)
  },
  visible(state, surface, visible) {
    if (sample(surface) && !visible) accented.delete(state)
  }
})
