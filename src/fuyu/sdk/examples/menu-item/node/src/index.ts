import { definePlugin, view } from '@fuyu-app/plugin'

export default definePlugin<{ done: boolean }, 'toggle'>({
  initial: () => ({ done: false }),
  view(state, _surface, env) {
    return view.button(env.text(state.done ? 'done' : 'todo'), 'toggle')
  },
  act(state, action) {
    if (action === 'toggle') state.done = !state.done
  }
})
