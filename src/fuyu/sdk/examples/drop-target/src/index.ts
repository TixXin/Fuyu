import { action, definePlugin, view } from '@fuyu/plugin'

type State = { last?: { target: 'editor' | 'photos' | 'blank'; count: number } }

export default definePlugin<State, 'dock-files'>({
  initial: () => ({}),
  view({ last }, _surface, env) {
    const tile = (id: string, name: string) => ({
      id,
      title: [{ text: env.text(id) }],
      lead: view.icon({ source: { name }, size: 'xl' })
    })
    const rows = [tile('editor', 'file-text'), tile('photos', 'image')]
    const dock = view.list({
      id: 'dock', name: env.text('dock'), total: rows.length, rows,
      cells: { columns: { count: 3 }, look: 'tile' },
      takes: true, on_files: action('dock-files')
    })
    const status = last
      ? env.text('result').replace('{target}', env.text(last.target)).replace('{count}', String(last.count))
      : env.text('hint')
    return view.column([dock, view.text(status)], { padded: true })
  },
  act(state, act, cx) {
    if (act !== 'dock-files' || cx.list !== 'dock') return
    const paths = cx.value
    if (!Array.isArray(paths) || !paths.every(path => typeof path === 'string')) return
    const row = cx.row
    if (row != null && row !== 'editor' && row !== 'photos') return
    state.last = { target: row ?? 'blank', count: paths.length }
  }
})
