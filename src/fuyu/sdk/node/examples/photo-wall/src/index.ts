import { definePlugin, IslandV1, points, view } from '@fuyu-app/plugin'

type Action = 'open' | 'clear' | 'opened' | { pick: number }
type State = { picked: number | null }

const shapes = [
  { asset: 'assets/dawn.svg', ratio: 480 / 320 },
  { asset: 'assets/pine.svg', ratio: 320 / 480 },
  { asset: 'assets/sea.svg', ratio: 1 },
  { asset: 'assets/dusk.svg', ratio: 560 / 280 },
  { asset: 'assets/clay.svg', ratio: 300 / 520 }
]
const total = 500
const shapeOf = (at: number) => shapes[(at * 7 + Math.floor(at / 3)) % shapes.length]!
const ratios = Array.from({ length: total }, (_, at) => shapeOf(at).ratio)
const colors = { base: view.color('#fff7ed', '#1c1310'), accent: view.color('#c2410c', '#fb923c') }

export default definePlugin<State, Action>({
  initial: () => ({ picked: null }),
  view(state, surface, env) {
    const say = (key: string, n: number) => env.text(key).replace('{n}', String(n))
    const head = view.column([
      view.text(env.text('title'), { size: 'l', bold: true }),
      view.text(say('count', total), { tone: 'dim', size: 's' }),
      ...(surface.point === points.IslandPage ? [view.button(env.text('open'), 'open', { style: 'primary' })] : [])
    ], { gap: 's', motion: { enter: { opacity: 0, y: 10 }, stagger: 60 } })
    const picked = state.picked == null ? [] : [view.row([
      view.text(say('picked', state.picked + 1), { grow: true }),
      view.button(env.text('clear'), 'clear', { size: 's' })
    ], {
      key: 'picked',
      padded: true,
      fill: 'card',
      backdrop: { color: view.color('#ea580c', '#7c2d12'), to: view.color('#c2410c', '#9a3412'), across: true, radius: 'medium' },
      motion: { enter: { opacity: 0, x: -24 }, leave: { opacity: 0, x: 24 }, millis: 200 }
    })]
    return view.column([
      head,
      ...picked,
      view.list({ id: 'photos', total, ratios, cells: { look: 'waterfall', columns: { least: 130 }, gap: 's' } })
    ], { padded: true, colors })
  },
  rows(_, __, ___, from, to, env) {
    return Array.from({ length: to - from }, (_, step) => {
      const at = from + step
      const name = env.text('photo').replace('{n}', String(at + 1))
      return { id: String(at), title: [{ text: name }], lead: view.image({ asset: shapeOf(at).asset, name }), on: view.action({ pick: at }) }
    })
  },
  act(state, action, cx) {
    if (action === 'open') return cx.run(cx.service(IslandV1).open_window({ window: 'wall' }), () => 'opened')
    if (action === 'opened') return
    state.picked = action === 'clear' ? null : action.pick
  }
})
