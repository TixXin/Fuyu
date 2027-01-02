import { definePlugin, IslandV1, points, view } from '@fuyu-app/plugin'

type Note = { id: number, text: string }
type State = { next: number, notes: Note[] }
type Action = 'open' | 'done' | 'write' | { tear: number } | { page: unknown, window: string }

const most = 50
const textOf = (value: unknown) => typeof value === 'string' ? value.trim().slice(0, 500) : ''

const addNote = (state: State, text: string) => {
  if (text && state.notes.length < most) state.notes.push({ id: state.next++, text })
}

const removeNote = (state: State, id: number) => {
  const at = state.notes.findIndex(note => note.id === id)
  if (at >= 0) state.notes.splice(at, 1)
}

export default definePlugin<State, Action>({
  initial: () => ({ next: 1, notes: [] }),
  start(_, cx) {
    cx.watch(IslandV1.events.page_message, null, message => ({ page: message.data, window: message.window }))
  },
  view(state, surface, env) {
    if (surface.point === points.Window) {
      return view.column([
        view.input({ key: 'write', name: env.text('write'), placeholder: env.text('write'), submit: view.action('write') }),
        ...state.notes.map(note => view.row([
          view.text(note.text),
          view.button(env.text('remove'), { tear: note.id })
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
    if (action === 'write') return addNote(state, textOf(cx.value))
    if ('tear' in action) return removeNote(state, action.tear)
    const said = action.page as { hello?: true, add?: unknown, remove?: unknown } | null
    addNote(state, textOf(said?.add))
    if (typeof said?.remove === 'number') removeNote(state, said.remove)
    cx.run(island.send_to_page({ window: action.window, data: { notes: state.notes, most } }), () => 'done')
  }
})
