import { definePlugin, DialogV1, view } from '@fuyu-app/plugin'

type State = { status: string }
type Act = 'files' | 'folder' | 'save' | { status: string }

export default definePlugin<State, Act>({
  initial: () => ({ status: '' }),
  start(state) {
    state.status = ''
  },
  view(state, _surface, env) {
    return view.column([
      view.button(env.text('files'), 'files'),
      view.button(env.text('folder'), 'folder'),
      view.button(env.text('save'), 'save'),
      ...(state.status ? [view.text(state.status)] : [])
    ])
  },
  act(state, act, cx) {
    if (typeof act !== 'string') {
      state.status = act.status
      return
    }
    const dialog = cx.service(DialogV1)
    const options = { signal: cx.signal }
    const text = cx.env.text
    async function choose() {
      switch (act) {
        case 'files': return dialog.open_files({ multiple: true }, options)
        case 'folder': return dialog.open_folder(null, options)
        case 'save': return dialog.save_file({ name: text('suggested') }, options)
      }
      throw new Error('Unknown action')
    }
    cx.run(choose(), paths => {
      if (paths === null) return { status: text('cancelled') }
      const count = Array.isArray(paths) ? paths.length : 1
      return { status: text('selected').replace('{count}', String(count)) }
    }, error => {
      const busy = error instanceof Error && 'code' in error && error.code === 'busy'
      return { status: text(busy ? 'busy' : 'failed') }
    })
  }
})
