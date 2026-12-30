import { createAnswers } from './answer.mjs'
import { decode, encode, error, failure, json, messageLimit, parseWire, size, stringifyWire } from './codec.mjs'
import { points, protocol } from './generated/services.mjs'
import { Services, blobs, settingsWriter } from './service.mjs'
import { checkRows, checkView, surface } from './view.mjs'
import { keyOf, Surfaces } from './widgets.mjs'

const slots = { [points.Collapsed]: 'Trail', [points.Line]: 'Line', [points.Banner]: 'Banner', [points.Hover]: 'Hover', [points.SideDock]: 'WingAction' }
const synced = result => {
  if (typeof result?.then === 'function') {
    Promise.resolve(result).catch(() => {})
    throw TypeError('Use cx.run for asynchronous work')
  }
  return result
}
function frames(messages) {
  const batches = []
  let current = [], used = 2
  for (const item of messages) {
    const length = size(stringifyWire(item))
    if (used + length + Number(current.length > 0) > messageLimit) {
      batches.push(current)
      current = []
      used = 2
    }
    used += length + Number(current.length > 0)
    current.push(item)
  }
  batches.push(current)
  return batches
}

function snapshot(value) {
  const body = json(value, false)
  const text = JSON.stringify(body)
  if (size(text) > 1 << 20) throw error('too-large', 'State or memory exceeds 1 MiB')
  return { body, text }
}

export function createRuntime(plugin, options = {}) {
  const { push, diagnostic = problem => console.warn(problem.code, problem.message), now = () => BigInt(Date.now()) } = options
  const texts = options.texts ?? plugin.texts ?? {}
  const surfaces = new Surfaces(send, changed)
  const cleanups = [], posted = []
  const life = new AbortController()
  let state, saved, kept, memory, started = false, stopped = false
  let dirty = false, retrySave = false, queued = false, busy = false, out = []
  const pending = []
  let retry, pendingBytes = 0
  const env = {
    settings: {}, locale: '', system: '', dataDir: '', frame: { width: 0, height: 0, dark: false },
    utcOffsetMinutes: 0,
    text(key) {
      const table = texts[env.locale.startsWith('zh') ? 'zh' : 'en']
      return table && Object.hasOwn(table, key) ? table[key] : key
    },
    isVisible: s => surfaces.isVisible(s),
    time() {
      const unixMs = now()
      const { utcOffsetMinutes } = env
      return { unixMs, utcOffsetMinutes, localMs: unixMs + BigInt(utcOffsetMinutes) * 60000n }
    }
  }
  function clock(type, value) {
    if (type === 'system.base.timer.Now') env.utcOffsetMinutes = value.utcOffsetMinutes
  }
  const services = new Services(send, context, post, diagnostic, clock)
  const settings = new Services(send, id => ({ service: contract => services.client(contract, id) }))
  const settingsName = '$fuyu.settings'
  const choices = { input: 'api.SettingsQuery', output: 'api.SettingsOptions' }
  settings.provide({ name: settingsName, methods: { options: choices } }, {
    options(query, { service, signal }) {
      if (!plugin.settingsOptions) throw error('unsupported', 'settings.options')
      return plugin.settingsOptions(state, query, { service, signal, env })
    }
  })

  function tryPush(frame) {
    try { push(frame) }
    catch (e) {
      if (e?.code === 'busy') return false
      diagnostic(failure(e))
    }
    return true
  }

  function flush() {
    while (pending.length && !stopped) {
      const { frame, cost } = pending[0]
      if (!tryPush(frame)) {
        retry = setTimeout(flush, 20)
        return
      }
      pending.shift()
      pendingBytes -= cost
    }
    retry = undefined
  }

  function deliver(frame) {
    if (!pending.length && tryPush(frame)) return
    const cost = size(stringifyWire(frame)) + 1024
    if (pendingBytes + cost > 2 * (messageLimit + 1024)) {
      diagnostic(failure('Pending Node messages exceed 8 MiB', 'busy'))
      return
    }
    pending.push({ frame, cost })
    pendingBytes += cost
    retry ??= setTimeout(flush, 20)
  }
  function schedule() {
    if (!busy && !queued && !stopped && push) {
      queued = true
      queueMicrotask(() => {
        queued = false
        if (stopped || (!out.length && !posted.length && !dirty)) return
        const batch = turn([])
        if (batch.length) {
          for (const frame of frames(batch)) deliver(frame)
        }
      })
    }
  }

  function send(message) {
    if (stopped) return
    const item = encode('api.Outbound', message)
    if (size(stringifyWire(item)) + 2 > messageLimit) throw error('too-large', 'Message exceeds 4 MiB')
    out.push(item)
    schedule()
  }
  function post(act, during) {
    if (stopped) return
    posted.push({ act, during })
    schedule()
  }
  function changed(s, list) {
    const key = keyOf(s)
    const same = m => m.changed && keyOf(m.changed.surface) === key
    if (out.some(m => same(m) && (m.changed.list === undefined || m.changed.list === list))) return
    if (list === undefined) out = out.filter(m => !same(m))
    send({ changed: list === undefined ? { surface: s } : { surface: s, list } })
  }
  function put(s, content) {
    const type = slots[s.point]
    if (!type) throw error('unsupported', s.point)
    const value = encode((type === 'WingAction' ? 'api.' : 'view.') + type, content)
    if (value.content) checkView(value.content)
    send({ put: { surface: s, content: value } })
  }
  const images = new Map(), answers = createAnswers({ images, done, send, diagnostic, live: () => !stopped })
  function context(during, user = {}, changes = surfaces.changes(user.surface)) {
    const cx = {
      env, ...user, ...changes.controls, signal: life.signal,
      post: act => post(act, during), answer: result => answers.give(during, result),
      run(task, then, failed) {
        const finish = (callback, value) => {
          if (stopped) return
          if (!callback) return diagnostic(failure(value))
          const act = callback(value)
          if (act !== undefined) post(act, during)
        }
        const image = images.get(during)
        if (image) image.pending++
        Promise.resolve(task).then(value => finish(then, value), e => finish(failed, e))
          .catch(e => diagnostic(failure(e))).finally(() => {
            if (image && images.has(during) && --image.pending === 0) {
              images.delete(during)
              done(during, null)
            }
          })
      },
      onDispose(cleanup) { if (!stopped) cleanups.push(cleanup) },
      service: contract => services.client(contract, during),
      provide: (contract, impl) => {
        if (!starting) throw TypeError('Register services in start')
        services.provide(contract, impl)
      },
      watch: (...args) => services.watch(...args),
      livePut: (name, seq, value) => send({ 'live.put': { name, seq, value } }),
      publish: (spec, value) => services.publish(spec, value, during), startAfresh: wanted => send({ afresh: { wanted } }),
      put, remove: surface => send({ remove: { surface } }),
      trail: (id, content) => put(surface(points.Collapsed, id), content),
      line: (id, content) => put(surface(points.Line, id), content),
      banner: (id, content) => put(surface(points.Banner, id), content),
      hideBanner: id => send({ remove: { surface: surface(points.Banner, id) } }),
      hover: (id, content) => put(surface(points.Hover, id), content),
      wingAction: (id, content) => put(surface(points.SideDock, id), content), removeWingAction: id => send({ remove: { surface: surface(points.SideDock, id) } }),
      get memory() { return memory },
      remember(value) { memory = json(value, false); dirty = true; schedule() }
    }
    cx.blobs = blobs(cx)
    cx.patchSettings = settingsWriter(cx)
    return cx
  }
  let starting = false
  function update(name, args, during, user, redraw = true, store = true) {
    if (retrySave && name !== 'stateSaved') {
      retrySave = false
      saved = undefined
    }
    if (store) dirty = true
    const changes = surfaces.changes(user?.surface)
    const cx = context(during, user, changes)
    synced(plugin[name]?.(state, ...args, cx))
    if (redraw) changes.refresh()
  }
  function start(m) {
    if (started || m.protocol !== protocol) throw error('unsupported', 'Start protocol ' + m.protocol)
    Object.assign(env, {
      locale: m.locale, system: m.system ?? '', settings: m.settings,
      dataDir: m.data_dir, utcOffsetMinutes: m.utc_offset_min
    })
    state = m.state == null ? plugin.initial() : json(m.state, false)
    saved = snapshot(state).text
    memory = m.memory == null ? null : json(m.memory, false)
    kept = snapshot(memory).text
    starting = true
    try {
      update('start', [], m.id, {}, false)
      started = true
      done(m.id, { serves: services.names() })
    } finally { starting = false }
  }
  function done(id, body) { send({ done: { id, body } }) }
  function saveMemory() {
    const next = snapshot(memory)
    if (next.text !== kept) {
      send({ memory: { body: next.body } })
      kept = next.text
    }
  }
  function save() {
    dirty = false
    try {
      const next = snapshot(state)
      if (next.text !== saved && !retrySave) {
        send({ state: { body: next.body } })
        saved = next.text
      }
      saveMemory()
    } catch (e) {
      diagnostic(failure(e))
      try { synced(plugin.stateSaved?.(state, false, context())) }
      catch (problem) { diagnostic(failure(problem)) }
    }
  }
  function dispose() {
    if (stopped) return
    stopped = true
    clearTimeout(retry)
    pending.length = 0
    pendingBytes = 0
    surfaces.clear()
    life.abort()
    answers.clear()
    settings.dispose()
    services.dispose()
    posted.length = 0
    for (const fn of cleanups.reverse()) {
      try { synced(fn()) } catch (e) { diagnostic(failure(e)) }
    }
    cleanups.length = 0
  }
  function dispatch(tag, m) {
    if (stopped) throw error('not-ready', 'Stopped')
    if (tag === 'start') return start(m)
    if (!started) throw error('not-ready', 'Expected start')
    switch (tag) {
      case 'call':
        if (!m.caller.length && m.service === settingsName && m.method === 'options') return settings.serve(m)
        return services.serve(m)
      case 'done': case 'part': case 'failed': return services.answer(tag, m)
      case 'cancel': answers.drop(m.id); settings.cancel(m.id); return services.cancel(m.id)
      case 'signal': return services.signal(m)
      case 'watch-failed': return services.watchFailed(m)
      case 'gap': return services.gap(m, plugin.eventsMissed
        ? () => update('eventsMissed', [m.watch, m.from, m.to])
        : undefined)
      case 'render': {
        const current = surfaces.render(env, m.surface, m.frame)
        return done(m.id, checkView(synced(plugin.view(state, m.surface, current))))
      }
      case 'drive':
        return update('drive', [m.name, m.value, m.final_value], undefined, {}, m.final_value, m.final_value)
      case 'rows': {
        const current = surfaces.env(env, m.surface)
        const rows = synced(plugin.rows?.(state, m.surface, m.list, m.from, m.to, current)) ?? []
        return done(m.id, checkRows(m.from, rows))
      }
      case 'act': {
        const { action, ...user } = m.act
        const current = surfaces.env(env, m.surface)
        return update('act', [json(parseWire(action))], m.seq || undefined, { ...user, surface: m.surface, env: current })
      }
      case 'visible':
        return surfaces.visible(env, m.surface, m.visible, current =>
          update('visible', [m.surface, m.visible], undefined, { surface: m.surface, env: current }, false))
      case 'delivery':
        if (m.surface.point === points.Banner) update('bannerDelivery', [m.surface.id, m.state], undefined, { deliveryRevision: m.revision })
        return
      case 'closed':
        surfaces.closed(m.surface, m.why)
        return update('bannerClosed', [m.surface.id, m.why])
      case 'settings':
        env.settings = m.values
        return update('settingsChanged', [])
      case 'command': {
        const value = m.input
        const loan = value && typeof value === 'object' && Object.keys(value).length === 1 && (typeof value.image === 'bigint' || Number.isSafeInteger(value.image))
        if (loan) {
          value.image = decode('u64', value.image)
          images.set(m.id, { pending: 0 })
        }
        answers.during(m.id, () => update('command', [m.command], m.id, Object.hasOwn(m, 'input') ? { value } : {}))
        if (answers.has(m.id) || images.get(m.id)?.pending) return
        images.delete(m.id)
        return done(m.id, null)
      }
      case 'saved':
        update('stateSaved', [m.saved])
        retrySave = !m.saved
        return
      case 'stop':
        update('stop', [], m.id, {}, false)
        saveMemory()
        return done(m.id, snapshot(state).body)
      default: throw error('unsupported', tag)
    }
  }
  function receive(item) {
    let message
    try { message = decode('api.Inbound', item) }
    catch (e) {
      const problem = failure(e, 'unsupported')
      const id = Object.values(item ?? {})[0]?.id
      if (id !== undefined) {
        try { send({ failed: { id: decode('u64', id), failure: problem } }); return } catch {}
      }
      diagnostic(problem)
      return
    }
    const [[tag, body]] = Object.entries(message)
    try { dispatch(tag, body) }
    catch (e) {
      if (tag === 'command') answers.drop(body.id)
      if (['start', 'render', 'rows', 'call', 'command', 'stop'].includes(tag)) send({ failed: { id: body.id, failure: failure(e) } })
      else diagnostic(failure(e))
    } finally {
      if (tag === 'stop' || (tag === 'start' && !started)) dispose()
    }
  }
  function turn(batch) {
    if (busy) throw error('busy', 'Recursive turn')
    busy = true
    try {
      if (pending.length && Array.isArray(batch) && batch.length) {
        clearTimeout(retry)
        retry = undefined
        out = pending.flatMap(item => item.frame).concat(out)
        pending.length = 0
        pendingBytes = 0
      }
      if (!Array.isArray(batch)) diagnostic(failure('Expected array', 'unsupported'))
      else for (const item of batch) receive(item)
      for (let round = 0; round < 32 && posted.length && !stopped; round++) {
        for (const { act, during } of posted.splice(0)) {
          try { update('act', [act], during) } catch (e) { diagnostic(failure(e)) }
        }
      }
      if (posted.length) diagnostic(failure('Too many posted actions', 'busy'))
      if (started && !stopped && dirty) save()
      const result = out
      out = []
      return result
    } finally { busy = false }
  }
  function turnJson(text, piece, count) {
    if (size(text) > messageLimit) throw error('too-large', 'Batch exceeds 4 MiB')
    let batch
    try { batch = parseWire(text) }
    catch (e) { diagnostic(failure(e, 'unsupported')); return '[]' }
    if (count !== undefined && (!Array.isArray(batch) || batch.length !== count)) throw TypeError('Wrong message count')
    const batches = frames(turn(batch))
    if (batches.length > 1 && !piece) throw error('too-large', 'Provide a PIECE callback for multi-frame answers')
    for (const earlier of batches.slice(0, -1)) piece(stringifyWire(earlier))
    return stringifyWire(batches.at(-1))
  }
  return { turn, turnJson, stringifyWire, dispose, get state() { return state } }
}

export function definePlugin(plugin) {
  let instance
  const definition = {
    ...plugin,
    createRuntime: options => createRuntime(definition, options),
    turn(batch, push) {
      instance ??= definition.createRuntime({ push })
      return instance.turn(batch)
    }
  }
  return definition
}
