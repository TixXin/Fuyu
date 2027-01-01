import { isDeepStrictEqual } from 'node:util'
import { setImmediate } from 'node:timers/promises'
import { decode, encode, error, failure, messageLimit, size, stringifyWire } from './codec.mjs'
import { IntentsV1, NotificationsV1, OwnSettingsV1, ServicesV1, points, protocol, features } from './generated/services.mjs'
import { controls, frameEvent } from './fake-controls.mjs'
import { FakeIntents } from './fake-intents.mjs'
import { Services } from './service.mjs'
import { createRuntime } from './runtime.mjs'
import { page, surface } from './view.mjs'
import { declarationKey, keyOf, Surfaces } from './widgets.mjs'

export class Fake {
  #id = 0n
  #now = 1800000000000n
  #points
  #provides
  #start = { protocol, settings: {}, locale: 'zh-CN', utc_offset_min: 480, data_dir: '', system: 'windows', view_features: features }
  #runtime
  #host
  #queue = []
  #taking = false
  #slots = new Map()
  #defaults = {}
  #frames
  #widgetUpdates = []
  #calls = new Map()
  #watches = new Map()
  #changed = []
  #edits = []
  #saved
  #names = []
  #afresh = false
  messages = []
  problems = []
  memory = null

  constructor(plugin, options = {}) {
    this.#runtime = createRuntime(plugin, {
      ...options, now: () => this.#now, diagnostic: p => this.problems.push(p), push: batch => this.#take(batch)
    })
    this.#host = new Services(reply => this.send(reply), () => ({ now: () => this.#now }), null, null, null)
  }

  manifest(packageJson) {
    const manifest = packageJson.fuyu ?? packageJson
    this.#points = new Set((manifest.points ?? []).map(p => declarationKey(surface(decode('api.Point', p.kind), p.id))))
    this.#provides = new Set(manifest.provides ?? [])
    for (const field of manifest.settings ?? []) {
      if (!Object.hasOwn(field, 'default')) continue
      this.#defaults[field.key] = field.default
      if (!Object.hasOwn(this.#start.settings, field.key)) this.setting(field.key, field.default)
    }
    return this
  }
  locale(value) { this.#start.locale = value; return this }
  system(value) { this.#start.system = value; return this }
  setting(key, value) { this.#start.settings = { ...this.#start.settings, [key]: value }; return this }
  state(value) { this.#start.state = value; return this }
  at(ms) { this.#now = ms; return this }
  utcOffset(minutes) { this.#start.utc_offset_min = minutes; return this }
  serve(contract, impl) { this.#host.provide(contract, impl); return this }
  now() { return this.#now }
  pass(ms) { this.#now += ms }
  plugin() { return this.#runtime.state }
  saved() { return this.#saved }
  serves() { return this.#names }
  calls() { return [...this.#calls.values()] }
  watches() { return [...this.#watches.values()] }
  wantsAfresh() { return this.#afresh }
  takeChanged() { return this.#changed.splice(0) }
  takeEdits() { return this.#edits.splice(0) }
  takeWidgetUpdates() { return this.#widgetUpdates.splice(0) }
  trail(id, instance) { return this.#slots.get(keyOf(surface(points.Collapsed, id, instance))) }
  banner(id, instance) { return this.#slots.get(keyOf(surface(points.Banner, id, instance))) }
  line(id, instance) { return this.#slots.get(keyOf(surface(points.Line, id, instance))) }
  hover(id, instance) { return this.#slots.get(keyOf(surface(points.Hover, id, instance))) }
  wingAction(id) { return this.#slots.get(keyOf(surface(points.SideDock, id))) }
  pressWing(id, edge) {
    const action = this.wingAction(id)
    if (!action || action.hidden || !action.command) throw Error('Wing action missing: ' + id)
    this.command(action.command, { edge, id })
  }

  start() {
    this.#saved = this.#start.state
    this.#names = this.#ask('start', { ...this.#start, memory: this.memory }).serves
    if (this.#provides && !isDeepStrictEqual(this.#provides, new Set(this.#names))) throw Error('Ready.serves differs from provides')
    return this
  }
  send(message) {
    if (size(stringifyWire([message])) > messageLimit) throw error('too-large', 'Inbound message exceeds 4 MiB')
    const event = frameEvent(message)
    const batch = this.#runtime.turn([message])
    if (event) this.#syncFrames(event, batch)
    this.#take(batch)
    if (message?.stop) this.#watches.clear()
    return batch
  }
  #syncFrames({ start, stop, render, visible, closed, invalidRender }, batch) {
    const succeeded = id => batch.some(m => m.done?.id === id) && !batch.some(m => m.failed?.id === id)
    if (start) {
      if (succeeded(start.id)) this.#frames = new Surfaces()
    } else if (stop) {
      this.#frames = undefined
    } else if (render && succeeded(render.id)) {
      this.#frames?.render({}, render.surface, render.frame)
    } else if (render || invalidRender) {
      this.#frames?.closed(render?.surface ?? invalidRender)
    } else if (visible) {
      this.#frames?.visible({}, visible.surface, visible.visible, () => {})
    } else if (closed) {
      this.#frames?.closed(closed.surface, closed.why)
    }
  }
  #ask(tag, fields) {
    const id = ++this.#id
    const answers = this.send({ [tag]: { ...fields, id } })
    const problem = answers.find(m => m.failed?.id === id)?.failed.failure
    if (problem) throw error(problem.code, problem.message, problem.permission)
    const result = answers.find(m => m.done?.id === id)
    if (!result && tag === 'command' && fields.input?.image !== undefined) return
    if (!result) throw Error('Missing reply to ' + tag)
    return result.done.body
  }
  #take(batch) {
    this.#queue.push(...batch)
    if (this.#taking) return
    this.#taking = true
    try {
      for (let i = 0; this.#queue.length; i++) {
        if (i >= 10000) throw Error('Fake host did not settle')
        const message = this.#queue.shift()
        this.messages.push(message)
        const [[tag, m]] = Object.entries(message)
        switch (tag) {
          case 'state': this.#saved = m.body; break
          case 'memory': this.memory = m.body; break
          case 'changed': this.#changed.push(m); break
          case 'edit': this.#edits.push(m); break
          case 'widget.update': this.#widgetUpdates.push(m); break
          case 'afresh': this.#afresh = m.wanted; break
          case 'put':
            if (this.#points && m.surface.point !== points.SideDock && !this.#points.has(declarationKey(m.surface))) throw Error('Undeclared surface: ' + m.surface.id)
            this.#slots.set(keyOf(m.surface), m.content)
            break
          case 'remove':
            if (this.#slots.delete(keyOf(m.surface)) && m.surface.point === points.Banner) {
              this.send({ closed: { surface: m.surface, why: 'withdrawn' } })
            }
            break
          case 'watch': this.#watches.set(m.id, m); break
          case 'unwatch': this.#watches.delete(m.id); break
          case 'cancel': this.#host.cancel(m.id); this.#calls.delete(m.id); break
          case 'call':
            if (!this.#host.names().includes(m.service)) this.#calls.set(m.id, m)
            else {
              try { this.#host.serve({ ...m, caller: ['@test/plugin'] }) }
              catch (e) { this.send({ failed: { id: m.id, failure: failure(e) } }) }
            }
            break
        }
      }
    } finally { this.#taking = false }
  }

  async settle() { await setImmediate() }
  reply(id, body) { this.#calls.delete(id); this.send({ done: { id, body } }) }
  part(id, body) { this.send({ part: { id, body } }) }
  fail(id, code, message) {
    this.#calls.delete(id)
    this.#watches.delete(id)
    this.send({ failed: { id, failure: { code, message } } })
  }
  emit(spec, value, param = null) {
    const input = encode(spec.input, param)
    const body = encode(spec.output, value)
    const matches = this.watches().filter(m => m.service === spec.service && m.signal === spec.signal &&
      m.kind === spec.kind && isDeepStrictEqual(m.body, input))
    for (const m of matches) this.send({ signal: { watch: m.id, seq: ++this.#id, body } })
    return matches.length
  }
  render(s = page(), frame = this.#frames?.env({}, s).frame ?? { width: 400, height: 400, dark: false }) {
    return decode('view.Node', this.#ask('render', { surface: s, frame }))
  }
  rows(s, list, from, to) {
    return decode('view.Rows', this.#ask('rows', { surface: s, list, from, to })).rows
  }
  show(surface = page()) { this.send({ visible: { surface, visible: true } }) }
  hide(surface = page()) { this.send({ visible: { surface, visible: false } }) }
  act(surface, act) { this.send({ act: { surface, seq: ++this.#id, act } }) }
  dropFiles(s, list, paths) {
    this.#dropFiles(s, list, undefined, paths)
  }
  dropFilesOn(s, list, row, paths) {
    if (typeof row !== 'string' || !row) throw TypeError('Expected a non-empty row id')
    this.#dropFiles(s, list, row, paths)
  }
  #dropFiles(s, list, row, paths) {
    const { item } = this.#find(s, (kind, x) => kind === 'list' && x.id === list)
    if (!item.takes || !item.on_files) throw Error('List does not accept files: ' + list)
    if (row !== undefined && !item.rows?.some((r, i) => i < item.total && r.id === row)) {
      throw Error('Row not loaded in ' + list + ': ' + row)
    }
    if (!Array.isArray(paths) || !paths.every(path => typeof path === 'string')) throw TypeError('Expected file paths')
    const act = { action: item.on_files, list, value: paths }
    if (row !== undefined) act.row = row
    this.act(s, act)
  }
  command(command, input) { this.#ask('command', input === undefined ? { command } : { command, input }) }
  async commandAnswer(command, input) {
    const id = ++this.#id
    this.send({ command: { command, input, id } })
    for (let turn = 0; turn < 100; turn++) {
      const reply = this.messages.find(m => m.done?.id === id || m.failed?.id === id)
      if (reply?.failed) throw error(reply.failed.failure.code, reply.failed.failure.message)
      if (reply) return reply.done.body; await setImmediate()
    }
    throw Error('Missing reply to command')
  }
  changeSettings(values) {
    this.#start.settings = { ...this.#start.settings, ...values }
    this.send({ settings: { values: this.#start.settings } })
  }
  applySettings({ set = {}, clear = [], seen = {} }) {
    const now = this.#start.settings
    if ([...Object.keys(set), ...clear].some(key => !isDeepStrictEqual(now[key], seen[key]))) {
      throw error('conflict', 'The setting has changed')
    }
    const next = { ...now, ...set }
    for (const key of clear) {
      if (Object.hasOwn(this.#defaults, key)) next[key] = this.#defaults[key]
      else delete next[key]
    }
    this.#start.settings = next
    this.send({ settings: { values: next } })
  }
  deliverBanner(id, revision, state, instance) {
    this.send({ delivery: { surface: surface(points.Banner, id, instance), revision, state } })
  }
  closeBanner(id, why, instance) {
    const s = surface(points.Banner, id, instance)
    this.#slots.delete(keyOf(s))
    this.send({ closed: { surface: s, why } })
  }
  #find(s, test) {
    const tree = s.point === points.Banner ? this.banner(s.id, s.instance) : this.render(s)
    const match = [...controls(tree)].find(({ kind, item }) => test(kind, item))
    if (!match || match.item.disabled) throw Error('Control missing or disabled on ' + s.id)
    return match
  }
  click(s, label) {
    const { item, location } = this.#find(s, (k, x) => k === 'button' && (x.label === label || x.name === label))
    this.act(s, { ...location, action: item.on })
  }
  tap(s, id) {
    for (const { kind, item, location } of controls(this.render(s))) {
      if (kind === 'row' && item.id === id) return this.act(s, { ...location, action: item.on })
      if (kind !== 'list' || item.total <= (item.rows?.length ?? 0)) continue
      for (let from = 0; from < item.total; from += 60) {
        const rows = this.rows(s, item.id, from, Math.min(item.total, from + 60))
        if (!rows.length) break
        const found = rows.find(row => row.id === id)
        if (found) return this.act(s, { list: item.id, row: id, action: found.on })
      }
    }
    throw Error('Row missing: ' + id)
  }
  doubleTap(s, id) {
    const press = (list, row) => {
      if (!row.on_double) throw Error('Row has no double action: ' + id)
      if (row.on) this.act(s, { list, row: id, action: row.on })
      this.act(s, { list, row: id, action: row.on_double })
    }
    for (const { kind, item } of controls(this.render(s))) {
      if (kind !== 'list') continue
      const loaded = item.rows?.find(row => row.id === id)
      if (loaded) return press(item.id, loaded)
      if (item.total <= (item.rows?.length ?? 0)) continue
      for (let from = 0; from < item.total; from += 60) {
        const rows = this.rows(s, item.id, from, Math.min(item.total, from + 60))
        if (!rows.length) break
        const found = rows.find(row => row.id === id)
        if (found) return press(item.id, found)
      }
    }
    throw Error('Row missing: ' + id)
  }
  toggle(s, label, value) {
    const { item, location } = this.#find(s, (k, x) => k === 'toggle' && x.label === label)
    this.act(s, { ...location, action: item.on, value })
  }
  slide(s, name, value) {
    const { item, location } = this.#find(s, (k, x) => k === 'slider' && x.name === name)
    this.act(s, { ...location, action: item.on, value })
  }
  fill(s, row, value) {
    const { item } = this.#find(s, (k, x) => k === 'form' && x.sections.some(section => section.rows.some(f => f.key === row)))
    this.act(s, { action: item.on, row, value })
  }
  #input(s, key, value, enter) {
    const { item, location } = this.#find(s, (k, x) => (k === 'input' || k === 'textarea') && x.key === key)
    if (enter || (item.send !== 'enter' && item.on)) this.act(s, { ...location, action: (enter && item.submit) || item.on, value })
  }
  submit(s, key, value) { this.#input(s, key, value, true) }
  typeInto(s, key, value) { this.#input(s, key, value, false) }
  texts(s = page()) {
    const result = []
    for (const { kind, item } of controls(this.render(s))) {
      if (kind === 'text') result.push(item.spans.map(span => span.text).join(''))
      else if (kind === 'row') result.push(item.title?.map(span => span.text).join('') ?? '')
      else if (item.label) result.push(item.label)
    }
    return result
  }
  stop() {
    try {
      this.#saved = this.#ask('stop', {})
      return this.#saved
    } finally { this.#host.dispose() }
  }
}

export const fake = (plugin, options) => new Fake(plugin, options)

export class FakeBus {
  #revision = 0n
  #ticket = 0n
  #services = new Map()
  #intents = new FakeIntents(() => ++this.#ticket)
  #notices = new Map()
  #host
  sent = []
  delivery = 'shown'
  locked = false

  constructor(host, caller) {
    this.#host = host
    host.serve(ServicesV1, {
      resolve: names => names.map(name => ({
        name, provider: null, phase: 'missing', revision: this.#revision, methods: 'unknown', ...this.#services.get(name)
      }))
    })
    this.serveIntents(host, caller)
    host.serve(OwnSettingsV1, { patch: patch => host.applySettings(patch) })
    host.serve(NotificationsV1, {
      show: ({ id, title, actions = [], replace }) => {
        if (!id.trim() || !title.trim() || actions.length > 2 || actions.some(a => !a.action.trim() || !a.label.trim()) ||
          new Set(actions.map(a => a.action)).size !== actions.length) throw error('bad-params', 'Invalid notification')
        if (!replace && this.#notices.has(id)) throw error('conflict', 'Already shown')
        const revision = ++this.#ticket
        if (this.delivery === 'unavailable') this.#notices.delete(id)
        else this.#notices.set(id, { actions, revision })
        return { id, state: this.delivery, revision }
      },
      close: id => { this.#notices.delete(id) }
    })
  }

  get targets() { return this.#intents.targets }
  set targets(targets) { this.set(targets) }
  set(targets) { this.#intents.set(targets) }
  setAnswering(targets) { this.#intents.setAnswering(targets) }
  reinstall(plugin) { this.#intents.reinstall(plugin) }
  setEnabled(plugin, enabled) { this.#intents.setEnabled(plugin, enabled) }

  serveIntents(host, caller) {
    const path = typeof caller === 'string' ? [caller] : caller?.slice()
    host.serve(IntentsV1, {
      find: (query, cx) => this.#intents.find(path ?? cx.caller, query),
      answering: (payload, cx) => this.#intents.answeringFor(path ?? cx.caller, payload),
      call: (request, cx) => {
        const answered = this.#intents.call(path ?? cx.caller, request)
        this.sent.push(request)
        return answered
      },
      dispatch: (request, cx) => {
        const receipt = this.#intents.dispatch(path ?? cx.caller, request)
        this.sent.push(request)
        return receipt
      }
    })
  }

  setService(name, provider, phase) {
    this.#services.set(name, { provider, phase })
    this.#host.emit(ServicesV1.events.changed, { revision: ++this.#revision, names: [name] })
  }

  press(id, seq, action = null) {
    const notice = this.#notices.get(id)
    if (this.locked && action !== null) return false
    if (!notice || notice.revision !== seq || (action !== null && !notice.actions.some(a => a.action === action))) return false
    this.#notices.delete(id)
    this.#host.emit(NotificationsV1.events.acted, { id, seq, action })
    return true
  }
}
