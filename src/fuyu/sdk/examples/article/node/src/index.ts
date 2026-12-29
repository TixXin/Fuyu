import { definePlugin, ShellIntegrationV1, TextV1, view } from '@fuyu-app/plugin'
import type { Node, Row, System } from '@fuyu-app/plugin'
import sample from '../../sample.json'

type State = { article: System.DataTextArticle | null; openFailed: boolean }
type Act =
  | { type: 'received'; article: System.DataTextArticle | null }
  | { type: 'open'; block: number; index: number }
  | { type: 'opened'; failed: boolean }

function links(block: System.DataTextArticleBlock) {
  switch (block.kind) {
    case 'heading':
    case 'paragraph':
    case 'list-item':
      return block.links
    default:
      return []
  }
}

export default definePlugin<State, Act>({
  initial: () => ({ article: null, openFailed: false }),
  start(state, cx) {
    state.article = null
    state.openFailed = false
    const { html, baseUrl } = sample
    cx.run(cx.service(TextV1).html({ html, baseUrl }),
      article => ({ type: 'received', article }),
      () => ({ type: 'received', article: null }))
  },
  act(state, act, cx) {
    switch (act.type) {
      case 'received':
        state.article = act.article
        break
      case 'open': {
        const block = state.article?.blocks[act.block]
        const target = block && links(block)[act.index]?.url
        if (!target || !(target.startsWith('https://') || target.startsWith('http://'))) return
        cx.run(cx.service(ShellIntegrationV1).open({ target }),
          () => ({ type: 'opened', failed: false }),
          () => ({ type: 'opened', failed: true }))
        break
      }
      case 'opened':
        state.openFailed = act.failed
        break
    }
  },
  view({ article, openFailed }, _surface, env) {
    if (!article) return view.text(sample.plain)
    const nodes: Node[] = []
    if (openFailed) nodes.push(view.text(env.text('failed')))
    if (article.truncated) nodes.push(view.text(env.text('cut'), { tone: 'dim' }))
    else if (!article.blocks.length) return view.text(env.text('empty'))

    let rows: Row[] = []
    function flush() {
      if (!rows.length) return
      nodes.push(view.list({ id: 'items-' + rows[0].id, name: env.text('items'), total: rows.length, rows }))
      rows = []
    }
    article.blocks.forEach((block, i) => {
      const buttons = links(block).map(({ label, url }, index) =>
        view.button(label, { type: 'open', block: i, index }, { name: url }))
      if (block.kind === 'list-item') {
        rows.push({ id: String(i), title: [{ text: block.text }], buttons: buttons.map(b => b.button) })
        return
      }
      flush()
      nodes.push(view.text(block.text, { bold: block.kind === 'heading' }), ...buttons)
    })
    flush()
    return view.column(nodes)
  }
})
