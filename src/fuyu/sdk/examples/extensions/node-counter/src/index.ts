import { definePlugin, view } from '@fuyu-app/plugin'

export default definePlugin<{ count: number }, never>({
  initial: () => ({ count: 0 }),
  view(state, _surface, env) {
    return view.text(env.text('count').replace('{n}', String(state.count)))
  },
  command(state, id) {
    if (id === 'add') state.count++
  },
  act() {}
})
