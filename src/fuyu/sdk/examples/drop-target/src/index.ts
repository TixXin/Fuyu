import { action, definePlugin, view, type Row } from '@fuyu-app/plugin'

type State = { last?: { list?: 'dock' | 'running'; target: 'editor' | 'photos' | 'blank'; count: number } }

export default definePlugin<State, 'dock-files'>({
  initial: () => ({}),
  view({ last }, _surface, env) {
    const tile = (id: string, name: string): Row => ({
      id,
      title: [{ text: env.text(id) }],
      lead: view.icon({ source: { name }, size: 'xl' })
    })
    const grid = (id: string, rows: Row[]) => view.column([
      view.list({
        id, name: env.text(id), total: rows.length, rows,
        cells: { columns: { count: 3 }, look: 'tile' },
        takes: true, on_files: action('dock-files')
      })
    ], { title: env.text(id), grow: true })
    const pinned = grid('dock', [tile('editor', 'file-text'), tile('photos', 'image')])
    const running = grid('running', [tile('editor', 'file-text')])
    const status = last
      ? env.text('result')
          .replace('{list}', env.text(last.list ?? 'dock'))
          .replace('{target}', env.text(last.target))
          .replace('{count}', String(last.count))
      : env.text('hint')
    return view.column([view.row([pinned, running]), view.text(status)], { padded: true })
  },
  act(state, act, cx) {
    const { list, row, value: paths } = cx
    if (act !== 'dock-files' || (list !== 'dock' && list !== 'running')) return
    if (row != null && row !== 'editor' && row !== 'photos') return
    if (row === 'photos' && list !== 'dock') return
    if (!Array.isArray(paths) || !paths.every(path => typeof path === 'string')) return
    state.last = { list, target: row ?? 'blank', count: paths.length }
  }
})
