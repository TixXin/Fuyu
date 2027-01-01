import { definePlugin, IslandV1, points, view } from '@fuyu-app/plugin'

type State = { notes: string[] }
type Action = 'open' | 'done' | 'write' | { tear: number } | { page: unknown, window: string }

const most = 50
const textOf = (value: unknown) => typeof value === 'string' ? value.trim().slice(0, 500) : ''

export default definePlugin<State, Action>({
  initial: () => ({ notes: [] }),
  start(_, cx) {
    cx.watch(IslandV1.events.page_message, null, message => ({ page: message.data, window: message.window }))
  },
  view(state, surface, env) {
    if (surface.point === points.Window) {
      return view.column([
        view.input({ key: 'write', name: env.text('write'), placeholder: env.text('write'), submit: view.action('write') }),
        ...state.notes.map((note, at) => view.row([
          view.text(note),
          view.button(env.text('remove'), { tear: at })
        ]))
      ])
    }
    return view.column([
      view.text(env.text('notes').replace('{n}', String(state.notes.length))),
      view.button(env.text('open'), 'open', { style: 'primary' })
    ])
  },
  act(state, action, cx) {
    if (action === 'done') return
    const island = cx.service(IslandV1)
    if (action === 'open') return cx.run(island.open_window({ window: 'board' }), () => 'done')
    if (action === 'write') {
      const note = textOf(cx.value)
      if (note && state.notes.length < most) state.notes.push(note)
      return
    }
    if ('tear' in action) {
      state.notes.splice(action.tear, 1)
      return
    }
    const said = action.page as { hello?: true, add?: unknown, remove?: unknown } | null
    const added = textOf(said?.add)
    if (added && state.notes.length < most) state.notes.push(added)
    if (typeof said?.remove === 'number') state.notes.splice(said.remove, 1)
    cx.run(island.send_to_page({ window: action.window, data: { notes: state.notes, most } }), () => 'done')
  }
})
