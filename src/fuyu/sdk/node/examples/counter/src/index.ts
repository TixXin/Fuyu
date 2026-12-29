import { definePlugin, view } from '@fuyu-app/plugin'

type State = { count: number }

export default definePlugin<State, 'add'>({
  initial: () => ({ count: 0 }),
  view(state, _surface, env) {
    return view.button(env.text('count').replace('{n}', String(state.count)), 'add')
  },
  act(state, action) {
    if (action === 'add') state.count++
  }
})
