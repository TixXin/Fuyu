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

const migrateNotes = (state: State) => {
  const existing = Array.isArray(state.notes) ? state.notes as Array<Note | string> : []
  let next = typeof state.next === 'number' && Number.isInteger(state.next) && state.next > 0 ? state.next : 1
  for (const note of existing) {
    if (typeof note !== 'string' && typeof note?.id === 'number' && note.id >= next) next = note.id + 1
  }
  state.notes = existing
    .map(note => typeof note === 'string' ? { id: next++, text: note } : note)
    .filter(note => typeof note?.id === 'number' && typeof note?.text === 'string')
  state.next = next
}

export default definePlugin<State, Action>({
  initial: () => ({ next: 1, notes: [] }),
  start(state, cx) {
    migrateNotes(state)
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
