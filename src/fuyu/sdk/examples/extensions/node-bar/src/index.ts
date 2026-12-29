import { CommandsV1, definePlugin, view, type Context, type Contracts, type Node } from '@fuyu-app/plugin'

type Key = Contracts.PluginsCommandsRun
type Item = { label: string; key: Key }
type State = { revision: number; items: Item[]; notice: string }
type Act =
  | 'refresh'
  | 'run_failed'
  | { kind: 'press'; revision: number; key: Key }
  | { kind: 'listed'; revision: number; pick: Key | null; items: Item[] | null }

function actions(all: Contracts.PluginsCommandsCommand[]): Item[] {
  const items: Item[] = []
  for (const c of all) {
    if (!c.plugin || !c.id || !c.actionSlots?.some(slot =>
      slot.owner === '@demo/node-bar' && slot.name === 'toolbar' && slot.version === 1
    )) continue
    const label = (c.pluginTitle || c.plugin) + ' · ' + (c.title || c.id)
    items.push({ label, key: { plugin: c.plugin, id: c.id } })
  }
  return items
}

function refresh(state: State, cx: Context<Act>, pick: Key | null = null) {
  const revision = ++state.revision
  state.items = []
  state.notice = 'loading'
  const commands = cx.service(CommandsV1)
  cx.run(commands.list(),
    all => ({ kind: 'listed', revision, pick, items: actions(all) }),
    () => ({ kind: 'listed', revision, pick, items: null }))
}

export default definePlugin<State, Act>({
  initial: () => ({ revision: 0, items: [], notice: '' }),
  start(state, cx) {
    const off = cx.watch(CommandsV1.events.changed, null, () => 'refresh', () => 'refresh', () => 'refresh')
    cx.onDispose(off)
    refresh(state, cx)
  },
  visible(state, _surface, visible, cx) {
    if (visible) refresh(state, cx)
  },
  eventsMissed(state, _watch, _from, _to, cx) {
    refresh(state, cx)
  },
  view(state, _surface, env) {
    const rows: Node[] = state.items.map(({ label, key }) =>
      view.button(label, { kind: 'press', revision: state.revision, key }))
    if (state.notice) rows.push(view.text(env.text(state.notice)))
    else if (!rows.length) rows.push(view.text(env.text('empty')))
    rows.push(view.button(env.text('refresh'), 'refresh'))
    return view.column(rows)
  },
  act(state, act, cx) {
    if (act === 'refresh' || act === 'run_failed') {
      refresh(state, cx)
      if (act === 'run_failed') state.notice = act
      return
    }
    if (act.revision !== state.revision) return
    if (act.kind === 'press') {
      refresh(state, cx, act.key)
      return
    }
    state.items = act.items ?? []
    if (!act.items) state.notice = 'failed'
    else if (state.notice === 'loading') state.notice = ''
    const pick = act.pick
    if (pick && state.items.some(({ key }) => key.plugin === pick.plugin && key.id === pick.id)) {
      cx.run(cx.service(CommandsV1).run({ plugin: pick.plugin, id: pick.id }), () => undefined, () => 'run_failed')
    }
  }
})
