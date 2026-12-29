import { definePlugin, ScreenV1, view, type SettingsOptions, type SettingsQuery, type System } from '@fuyu-app/plugin'

type Display = System.CaptureScreenDisplay
type Session = { displays: Display[]; unit: 'pt' | 'px' }

const PRIMARY = 'primary'
const sessions = new WeakMap<object, Session>()

function pick(displays: Display[], id: string) {
  const selected = id === PRIMARY ? undefined : displays.find(d => d.id === id)
  return selected ?? displays.find(d => d.primary) ?? displays[0]
}

function layouts(display: Display) {
  const { width, height } = display.workArea
  return width >= height ? ['1 × 1', '2 × 1', '3 × 1'] : ['1 × 1', '1 × 2', '1 × 3']
}

function label(display: Display, unit: string) {
  return `${display.id} · ${display.bounds.width}×${display.bounds.height} ${unit}`
}

function choices(query: SettingsQuery, displays: Display[], unit: string): SettingsOptions {
  const { key, options_from, values } = query
  if (key === 'screen' && options_from === 'screens') {
    const items = [{ value: PRIMARY, zh: '跟随主屏', en: 'Follow primary' }]
    const seen = new Set([PRIMARY])
    for (const display of displays) {
      if (seen.has(display.id)) continue
      seen.add(display.id)
      const title = label(display, unit)
      items.push({ value: display.id, zh: title, en: title })
    }
    return { key, items }
  }
  if (key === 'layout' && options_from === 'layouts') {
    if (typeof values.screen !== 'string') throw Object.assign(new Error('screen'), { code: 'bad-params' })
    const display = pick(displays, values.screen)
    return { key, items: display ? layouts(display) : [] }
  }
  throw Object.assign(new Error('settings.options'), { code: 'unsupported' })
}

export default definePlugin<object, Display[]>({
  initial: () => ({}),
  start(state, cx) {
    sessions.set(state, { displays: [], unit: cx.env.system === 'macos' ? 'pt' : 'px' })
    cx.watch(ScreenV1.states.displays, null, screens => screens.displays)
  },
  act(state, displays) {
    const session = sessions.get(state)
    if (session) session.displays = displays
  },
  async settingsOptions(state, query, cx) {
    const { displays } = await cx.service(ScreenV1).displays(null, { signal: cx.signal })
    return choices(query, displays, sessions.get(state)?.unit ?? 'px')
  },
  view(state, _surface, env) {
    const session = sessions.get(state)
    const id = typeof env.settings.screen === 'string' ? env.settings.screen : PRIMARY
    const display = session && pick(session.displays, id)
    if (!session || !display) return view.text(env.text('none'))
    const saved = typeof env.settings.layout === 'string' ? env.settings.layout : '1 × 1'
    const works = layouts(display).includes(saved)
    const current = works ? saved : '1 × 1'
    const lines = [label(display, session.unit), `${env.text('current')} · ${current}`]
    if (id !== PRIMARY && id !== display.id) lines.push(env.text('disconnected'))
    if (!works) lines.push(env.text('fallback'))
    return view.text(lines.join('\n'))
  }
})
