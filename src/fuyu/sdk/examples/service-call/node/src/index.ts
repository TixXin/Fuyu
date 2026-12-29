import { defineService, definePlugin, view } from '@fuyu-app/plugin'

type Tally = {
  methods: { add: [{ by: number }, { total: number }] }
  states: { total: [null, { total: number }] }
}
const shape = { methods: { add: {} }, states: { total: {} } }
const NodeTally = defineService<Tally>('@demo/node-tally/v1', shape)
const RustTally = defineService<Tally>('@demo/rust-tally/v1', shape)

type State = { total: number; theirs: number | null; problem: string | null }
type Act = 'press' | 'added' | { theirs: number } | { problem: string }

export default definePlugin<State, Act>({
  initial: () => ({ total: 0, theirs: null, problem: null }),
  start(state, cx) {
    cx.provide(NodeTally, {
      add({ by }, call) {
        state.total += by
        call.post('added')
        return { total: state.total }
      }
    })
    cx.publish(NodeTally.states.total, { total: state.total })
    cx.watch(RustTally.states.total, null, tally => ({ theirs: tally.total }))
  },
  act(state, act, cx) {
    if (act === 'press') {
      cx.run(cx.service(RustTally).add({ by: 1 }), tally => ({ theirs: tally.total }), error => ({ problem: (error as { code: string }).code }))
    } else if (act === 'added') {
      cx.publish(NodeTally.states.total, { total: state.total })
    } else if ('theirs' in act) {
      state.theirs = act.theirs
      state.problem = null
    } else {
      state.problem = act.problem
    }
  },
  view(state, _surface, env) {
    return view.column([
      view.text(env.text('mine').replace('{count}', String(state.total))),
      view.text(env.text('theirs').replace('{count}', state.problem ?? String(state.theirs ?? '-'))),
      view.button(env.text('press'), 'press')
    ])
  }
})
