import { definePlugin, IslandV1, view } from '@fuyu-app/plugin'

type State = { notes: string[] }
type Action = 'open' | 'done' | { page: unknown, window: string }

const most = 50
const textOf = (value: unknown) => typeof value === 'string' ? value.trim().slice(0, 500) : ''

export default definePlugin<State, Action>({
  initial: () => ({ notes: [] }),
  start(_, cx) {
    cx.watch(IslandV1.events.page_message, null, message => ({ page: message.data, window: message.window }))
  },
  view(state, _, env) {
    return view.column([
      view.text(env.text('notes').replace('{n}', String(state.notes.length))),
      view.button(env.text('open'), 'open', { style: 'primary' })
    ])
  },
  act(state, action, cx) {
    if (action === 'done') return
    const island = cx.service(IslandV1)
    if (action === 'open') return cx.run(island.open_window({ window: 'page' }), () => 'done')
    const said = action.page as { hello?: true, add?: unknown, remove?: unknown } | null
    const added = textOf(said?.add)
    if (added && state.notes.length < most) state.notes.push(added)
    if (typeof said?.remove === 'number') state.notes.splice(said.remove, 1)
    cx.run(island.send_to_page({ window: action.window, data: { notes: state.notes, most } }), () => 'done')
  }
})
