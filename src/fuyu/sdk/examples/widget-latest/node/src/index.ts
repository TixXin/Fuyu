import {
  definePlugin, points, surface, TimerV1, view,
  type Context, type Env, type Surface, type WidgetSnapshot
} from '@fuyu-app/plugin'

const widgetId = 'city'
const maxCards = 32
const maxWaitsPerCard = 8
const declaration = surface(points.Widget, widgetId)

type City = 'hangzhou' | 'suzhou'
type Choice = { kind: 'choose'; instance: string; revision: string; city: City }
type Request = { instance: string; revision: bigint; city: City }
type Act = Choice | { kind: 'finished'; request: Request; ok: boolean }
type Card = {
  waits: number
  latest?: { request: Request; stage: 'waiting' | 'sent' | 'failed' | 'busy' }
}
type Cards = Map<string, Card>
const sessions = new WeakMap<object, Cards>()

function instance(s: Surface) {
  if (s.point === points.Widget && s.id === widgetId && s.instance) return s.instance
}

function current(s: Surface, env: Env) {
  const id = instance(s)
  const widget = env.frame.widget
  if (id && id === env.widgetInstance && widget?.instance === id) return widget
}

function cityKey(widget: WidgetSnapshot) {
  const city = widget.config.city
  if (city === undefined) return 'shanghai'
  return city === 'shanghai' || city === 'hangzhou' || city === 'suzhou' ? city : 'unknown'
}

function status(cards: Cards, widget: WidgetSnapshot, env: Env) {
  const card = cards.get(widget.instance)
  if (!card && cards.size >= maxCards) return env.text('busy')
  const latest = card?.latest
  if (latest && latest.request.revision === widget.revision) {
    if (latest.stage === 'failed' || latest.stage === 'busy') return env.text(latest.stage)
    return `${env.text(latest.stage)} · ${env.text(latest.request.city)}`
  }
  return `${env.text('revision')} ${widget.revision}`
}

function choose(cards: Cards, pick: Choice, cx: Context<Act>) {
  if (!cx.surface || !cx.env.isVisible(cx.surface)) return
  const widget = current(cx.surface, cx.env)
  if (!widget || widget.instance !== pick.instance || String(widget.revision) !== pick.revision) return
  if (pick.city !== 'hangzhou' && pick.city !== 'suzhou') return

  const { instance, revision } = widget
  let card = cards.get(instance)
  if (!card) {
    if (cards.size >= maxCards) return
    card = { waits: 0 }
    cards.set(instance, card)
  }
  const request: Request = { instance, revision, city: pick.city }
  if (card.waits >= maxWaitsPerCard) {
    card.latest = { request, stage: 'busy' }
    return
  }
  card.latest = { request, stage: 'waiting' }
  card.waits++
  const millis = pick.city === 'hangzhou' ? 8000n : 2000n
  cx.run(
    cx.service(TimerV1).wait({ millis }),
    () => ({ kind: 'finished', request, ok: true }),
    () => ({ kind: 'finished', request, ok: false })
  )
}

function hide(cards: Cards, id: string) {
  const card = cards.get(id)
  if (!card) return
  delete card.latest
  if (!card.waits) cards.delete(id)
}

function finish(cards: Cards, request: Request, ok: boolean, cx: Context<Act>) {
  const { instance, revision, city } = request
  const card = cards.get(instance)
  if (!card) return
  card.waits--
  const latest = card.latest
  if (!latest) {
    if (!card.waits) cards.delete(instance)
    return
  }
  if (latest.request !== request || latest.stage !== 'waiting') return
  const target = surface(points.Widget, widgetId, instance)
  if (!cx.env.isVisible(target)) return hide(cards, instance)
  latest.stage = ok ? 'sent' : 'failed'
  if (ok) cx.updateWidget(instance, revision, { city })
  cx.redraw(target)
}

export default definePlugin<object, Act>({
  initial: () => ({}),
  start(state) {
    sessions.set(state, new Map())
  },
  view(state, s, env) {
    const widget = current(s, env)
    if (!widget) return view.text(env.text('legacy'))
    const title = `${env.text('current')} ${env.text(cityKey(widget))} · ${widget.instance}`
    const pick = (city: City): Choice => ({
      kind: 'choose', instance: widget.instance, revision: String(widget.revision), city
    })
    return view.column([
      view.text(title, { bold: true, lines: 1 }),
      view.text(status(sessions.get(state)!, widget, env), { tone: 'dim', size: 's', lines: 1 }),
      view.row([
        view.button(env.text('slow'), pick('hangzhou'), { size: 's' }),
        view.button(env.text('fast'), pick('suzhou'), { size: 's' })
      ], { gap: 'xs', wrap: true })
    ], { gap: 'xs' })
  },
  act(state, act, cx) {
    const cards = sessions.get(state)!
    if (act?.kind === 'choose') choose(cards, act, cx)
    if (act?.kind === 'finished' && !cx.surface) finish(cards, act.request, act.ok, cx)
    cx.redraw(declaration)
  },
  visible(state, s, shown) {
    const id = instance(s)
    if (!shown && id) hide(sessions.get(state)!, id)
  },
  stop(state) {
    sessions.delete(state)
  }
})
