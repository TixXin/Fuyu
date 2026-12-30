import {
  definePlugin, IslandV1, points, ScreenV1, view,
  type Context, type Contracts, type Env, type Node
} from '@fuyu-app/plugin'

const docks = ['a', 'b'] as const
type Dock = typeof docks[number]
type Request = 'open' | 'move' | 'close'
type Info = Contracts.IslandWindowsWindowInfo
type Slot = {
  live: boolean
  pending?: Request
  deferred: boolean
  serial: number
  position?: Info['bounds']
  error?: { request: Request; code: string }
}
type Session = {
  slots: Record<Dock, Slot>
  selection: ReturnType<typeof selection>
  screens?: Set<string>
  editing: boolean
  panelError?: string
  interrupted: boolean
}
type Act =
  | 'both' | 'closeHere' | 'settings' | 'follow' | 'interrupted'
  | { op: Request; dock: Dock }
  | { done: Dock; request: Request; serial: number; error?: string }
  | { edited: true; error?: string }
  | { changed: Info }
  | { screens: string[] }

const sessions = new WeakMap<object, Session>()

function selection(env: Env) {
  const { screen, b_screen } = env.settings
  return {
    shared: typeof screen === 'string' ? screen : 'primary',
    override: typeof b_screen === 'string' ? b_screen : undefined
  }
}

function slot(): Slot {
  return { live: false, deferred: false, serial: 0 }
}

function dockOf(id?: string) {
  return docks.find(dock => id === `bar#${dock}`)
}

function code(error: unknown) {
  return error && typeof error === 'object' && 'code' in error ? String(error.code) : 'unknown'
}

function request(state: Session, dock: Dock, op: Request, cx: Context<Act>) {
  const s = state.slots[dock]
  if (s.pending === 'open' || s.pending === 'close') {
    if (op === 'move') s.deferred = true
    return
  }
  if (op === 'open' ? s.pending : !s.live) return
  const serial = ++s.serial
  s.pending = op
  delete s.error
  const island = cx.service(IslandV1)
  const id = `bar#${dock}`
  const task = op === 'open' ? island.open_window({ window: 'bar', instance: dock })
    : op === 'close' ? island.close_window({ window: id })
    : island.update_window({ id })
  const receipt = { done: dock, request: op, serial }
  cx.run(task, () => receipt, error => ({ ...receipt, error: code(error) }))
}

function closed(s: Slot) {
  s.live = false
  s.deferred = false
  delete s.position
  delete s.pending
}

function finish(state: Session, act: Extract<Act, { done: Dock }>, cx: Context<Act>) {
  const s = state.slots[act.done]
  if (s.serial !== act.serial) return
  const op = act.request
  if (!s.pending) {
    if (op === 'open' && act.error) s.error = { request: op, code: act.error }
    return
  }
  delete s.pending
  if (act.error) {
    if (act.error === 'not-found') closed(s)
    s.error = { request: op, code: act.error }
  } else if (op === 'close') closed(s)
  else s.live = true
  if (s.deferred) {
    s.deferred = false
    if (s.live) request(state, act.done, 'move', cx)
  }
}

export default definePlugin<object, Act>({
  initial: () => ({}),
  start(state, cx) {
    sessions.set(state, {
      slots: { a: slot(), b: slot() }, selection: selection(cx.env), editing: false, interrupted: false
    })
    const interrupted = (): Act => 'interrupted'
    cx.onDispose(cx.watch(IslandV1.events.window_changed, null, changed => ({ changed }), interrupted))
    cx.onDispose(cx.watch(ScreenV1.states.displays, null, list => ({
      screens: list.displays.map(d => d.id)
    }), interrupted))
  },
  eventsMissed(state) {
    sessions.get(state)!.interrupted = true
  },
  async settingsOptions(_state, { key, options_from }, cx) {
    if (options_from !== 'screens' || (key !== 'screen' && key !== 'b_screen')) {
      throw Object.assign(new Error('settings.options'), { code: 'unsupported' })
    }
    const { displays } = await cx.service(ScreenV1).displays(null, { signal: cx.signal })
    const items = [{ value: 'primary', zh: '跟随主屏', en: 'Follow primary' }]
    const seen = new Set(['primary'])
    for (const d of displays) {
      if (!d.id || seen.has(d.id)) continue
      seen.add(d.id)
      const label = `${d.id} · ${d.bounds.width}×${d.bounds.height}`
      items.push({ value: d.id, zh: label, en: label })
    }
    return { key, items }
  },
  settingsChanged(state, cx) {
    const session = sessions.get(state)!
    const before = session.selection
    const next = selection(cx.env)
    session.selection = next
    const shared = next.shared !== before.shared
    if (shared) request(session, 'a', 'move', cx)
    if (next.override !== before.override || (shared && next.override === undefined)) {
      request(session, 'b', 'move', cx)
    }
  },
  act(state, act, cx) {
    const session = sessions.get(state)!
    if (typeof act === 'string') {
      switch (act) {
        case 'both':
          for (const dock of docks) request(session, dock, 'open', cx)
          break
        case 'closeHere': {
          const dock = dockOf(cx.surface?.id)
          if (dock) request(session, dock, 'close', cx)
          break
        }
        case 'settings':
        case 'follow': {
          if (session.editing) return
          session.editing = true
          delete session.panelError
          const task = act === 'follow' ? cx.patchSettings({ b_screen: null }) : cx.service(IslandV1).settings({})
          cx.run<void | null>(task, () => ({ edited: true }), error => ({ edited: true, error: code(error) }))
          break
        }
        case 'interrupted':
          session.interrupted = true
          break
      }
    } else if ('op' in act) {
      request(session, act.dock, act.op, cx)
    } else if ('done' in act) {
      finish(session, act, cx)
    } else if ('edited' in act) {
      session.editing = false
      session.panelError = act.error
    } else if ('changed' in act) {
      const info = act.changed
      const dock = dockOf(info.id)
      if (!dock) return
      const s = session.slots[dock]
      if (info.closed) {
        if (s.live || s.pending !== 'open') closed(s)
      } else {
        s.live = true
        s.position = info.bounds
      }
    } else {
      session.screens = new Set(act.screens)
    }
  },
  view(state, surface, env) {
    if (surface.point === points.Window) {
      const dock = dockOf(surface.id)
      if (!dock) return view.text(surface.id)
      const { width, height } = env.frame
      const size = `${width}×${height}`
      if (width < 230 || height < 46) return view.button(`${env.text(`close_${dock}`)} · ${size}`, 'closeHere')
      const label = `${env.text(dock)} · ${size}`
      return view.row([
        view.text(label, { bold: true }),
        view.button(env.text(`close_${dock}`), 'closeHere', { style: 'ghost' })
      ], { align: 'between', padded: true })
    }
    const session = sessions.get(state)!
    const busy = docks.some(dock => session.slots[dock].pending)
    const rows: Node[] = [
      view.row([
        view.button(env.text('both'), 'both', { style: 'primary', disabled: busy }),
        view.button(env.text('settings'), 'settings', { disabled: session.editing }),
        view.button(env.text('follow'), 'follow', { disabled: session.editing || session.selection.override === undefined })
      ], { wrap: true }),
      view.text(env.text('overlap'), { tone: 'dim', size: 's' })
    ]
    if (session.panelError) rows.push(problem(env, session.panelError))
    if (session.interrupted) rows.push(view.text(env.text('watch'), { tone: 'warn' }))
    for (const dock of docks) rows.push(card(session, dock, env))
    return view.column(rows)
  }
})

function problem(env: Env, code: string) {
  const keys: Record<string, string> = {
    busy: 'busy', 'bad-params': 'invalid', 'not-found': 'missing', 'not-ready': 'unready',
    conflict: 'conflict', cancelled: 'cancelled', unsupported: 'unsupported'
  }
  return view.text(`${env.text(keys[code] ?? 'failed')} · ${code}`, { tone: 'warn' })
}

function card(session: Session, dock: Dock, env: Env) {
  const s = session.slots[dock]
  const { shared, override } = session.selection
  const separate = dock === 'b' && override !== undefined
  const target = separate ? override : shared
  let label = target === 'primary' ? env.text('primary') : target
  if (target !== 'primary' && session.screens && !session.screens.has(target)) {
    label += ` · ${env.text('offline')}`
  }
  const open = `${s.live ? 'find' : 'open'}_${dock}`
  const buttons = [
    view.button(env.text(open), { op: 'open', dock }, { disabled: !!s.pending }),
    view.button(env.text(`close_${dock}`), { op: 'close', dock }, {
      style: 'ghost', disabled: !s.live || s.pending === 'open' || s.pending === 'close'
    })
  ]
  const details: Node[] = []
  if (s.error) {
    details.push(problem(env, s.error.code))
    if (s.live && s.error.request === 'move') buttons.push(view.button(env.text('retry'), { op: 'move', dock }))
  } else {
    const status = s.pending ? { open: 'opening', move: 'moving', close: 'closing' }[s.pending]
      : s.live ? 'accepted' : 'closed'
    details.push(view.text(env.text(status)))
  }
  if (s.live) {
    const unit = env.system === 'macos' ? 'pt' : 'px'
    const position = s.position
      ? `${env.text('position')} · (${s.position.x}, ${s.position.y}) ${unit}`
      : env.text('unknown')
    details.push(view.text(position, { tone: 'dim', size: 's' }))
  }
  return view.column([
    view.row([
      view.text(`${env.text(dock)} · bar#${dock}`, { bold: true }),
      view.row(buttons, { wrap: true })
    ], { align: 'between', wrap: true }),
    view.text(`${env.text(separate ? 'override' : 'default')} · ${label}`),
    view.row(details, { wrap: true })
  ], { gap: 'xs', fill: 'card', padded: true })
}
