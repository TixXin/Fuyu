import { decode, encode, error, failure, size, synced } from './codec.mjs'
import { BlobV1, OwnSettingsV1 } from './generated/services.mjs'

const cancelled = () => error('cancelled', 'Cancelled')
const route = ({ service, signal, kind }) => ({ service, signal, kind })
const cause = during => during === undefined ? {} : { during }
const maxOutputBytes = 3 * (4 << 20)
const maxWaiting = 64
const customName = /^@[a-z0-9][a-z0-9-]{0,63}\/[a-z0-9][a-z0-9-]{0,63}\/v[1-9][0-9]*$/
const nothing = (spec, value) => spec === 'json' && value === undefined ? null : value

export function defineService(name, { methods = {}, states = {}, events = {} } = {}) {
  if (typeof name !== 'string' || !customName.test(name)) throw TypeError('Expected a service name like @author/name/v1')
  const map = (source, build) => Object.fromEntries(Object.entries(source).map(([key, options]) => [key, build(key, options)]))
  const signals = (source, kind) => map(source, (signal, { param = false }) =>
    ({ service: name, signal, kind, input: param ? 'json' : '()', output: 'json' }))
  return {
    name,
    methods: map(methods, (method, { stream = false, budgetMs = 30000 }) => {
      if (!Number.isInteger(budgetMs) || budgetMs < 1 || budgetMs > 0xffffffff) throw TypeError('Bad budgetMs: ' + method)
      return { input: 'json', output: 'json', stream, budget_ms: budgetMs }
    }),
    states: signals(states, 'state'),
    events: signals(events, 'event')
  }
}

function collect(job, body) {
  const parts = job.parts ??= { count: 0 }
  switch (job.spec.split) {
    case 'output_parts': {
      const part = decode(job.spec.output, body)
      const output = parts.value ??= { stdout: '', stderr: '', truncated: false }
      for (const key of ['stdout', 'stderr']) {
        const bytes = (parts[key] ?? 0) + size(part[key])
        if (bytes > maxOutputBytes) throw error('too-large', 'Too much process output')
        parts[key] = bytes
        output[key] += part[key]
      }
      output.code = part.code ?? null
      output.truncated ||= part.truncated
      break
    }
    case 'pending_parts': {
      const waiting = parts.value ??= []
      if (Array.isArray(body) && waiting.length + body.length > maxWaiting) {
        throw error('too-large', 'Too many pending requests')
      }
      waiting.push(...decode(job.spec.output, body))
      break
    }
    default: throw TypeError('Unexpected part')
  }
  parts.count++
}

export class Services {
  #next = 0n
  #pending = new Map()
  #watching = new Map()
  #providers = new Map()
  #serving = new Map()
  #closed = false

  constructor(send, context, post, diagnostic, clock) {
    Object.assign(this, { send, context, post, diagnostic, clock })
  }

  names() { return [...this.#providers.keys()] }

  provide(contract, impl) {
    if (this.#providers.has(contract.name)) throw TypeError('Already provided: ' + contract.name)
    this.#providers.set(contract.name, { contract, impl })
  }

  serve({ id, service, method, body, caller }) {
    const provider = this.#providers.get(service)
    if (!provider) throw error('not-ready', service)
    const { contract, impl } = provider
    if (!Object.hasOwn(contract.methods, method) || typeof impl[method] !== 'function') throw error('no-method', method)
    const spec = contract.methods[method]
    let input
    try { input = decode(spec.input, body) }
    catch (e) { throw error('bad-params', e.message) }
    const controller = new AbortController()
    this.#serving.set(id, controller)
    const active = () => this.#serving.get(id) === controller
    const reject = e => {
      if (!active()) return
      this.#serving.delete(id)
      this.send({ failed: { id, failure: failure(e) } })
    }
    const done = value => {
      if (!active()) return
      try {
        const answer = spec.stream ? null : encode(spec.output, nothing(spec.output, value))
        this.send({ done: { id, body: answer } })
        this.#serving.delete(id)
      } catch (e) { reject(e) }
    }
    const part = value => {
      if (!active()) return
      if (!spec.stream) throw TypeError('Not a streaming method')
      try { this.send({ part: { id, body: encode(spec.output, value) } }) }
      catch (e) { reject(e); controller.abort() }
    }
    try {
      const result = impl[method](input, { ...this.context(id), caller, signal: controller.signal, part })
      if (typeof result?.then === 'function') Promise.resolve(result).then(done, reject)
      else done(result)
    } catch (e) { reject(e) }
  }

  cancel(id) {
    const controller = this.#serving.get(id)
    this.#serving.delete(id)
    controller?.abort()
  }

  client(contract, during) {
    const methods = Object.fromEntries(Object.entries(contract.methods).map(([method, spec]) =>
      [method, (input, options) => this.call(contract.name, method, spec, input, options, during)]
    ))
    return { ...methods, methods }
  }

  call(service, method, spec, input, { signal, onPart } = {}, during) {
    return new Promise((resolve, reject) => {
      if (signal?.aborted || this.#closed) throw cancelled()
      if (spec.stream && typeof onPart !== 'function') throw error('bad-params', 'Expected onPart for a stream')
      const id = ++this.#next
      let body
      try { body = encode(spec.input, nothing(spec.input, input)) }
      catch (e) { throw error('bad-params', e.message) }
      const abort = (reason = cancelled()) => {
        if (!this.#pending.has(id)) return
        finish()
        reject(reason)
        this.send({ cancel: { id } })
      }
      const onAbort = () => abort()
      const finish = () => {
        this.#pending.delete(id)
        signal?.removeEventListener('abort', onAbort)
      }
      this.#pending.set(id, { spec, onPart, finish, resolve, reject, abort })
      signal?.addEventListener('abort', onAbort, { once: true })
      try {
        this.send({ call: { id, service, method, body, budget_ms: spec.budget_ms, ...cause(during) } })
      } catch (e) { finish(); reject(e) }
    })
  }

  answer(tag, { id, failure: problem, body }) {
    if (tag === 'failed' && this.#watching.has(id)) {
      return this.watchFailed({ watch: id, failure: problem, retrying: false })
    }
    const job = this.#pending.get(id)
    if (!job) return
    const { spec } = job
    if (tag === 'part') {
      try {
        if (spec.stream) job.onPart(decode(spec.output, body))
        else collect(job, body)
      } catch (e) {
        job.abort(spec.split && e?.code === 'too-large' ? e : error('bad-result', e?.message ?? String(e)))
      }
      return
    }
    job.finish()
    if (tag === 'failed') job.reject(error(problem.code, problem.message, problem.permission))
    else {
      try {
        if (job.parts && body !== job.parts.count) throw TypeError('Incomplete answer')
        const result = job.parts ? job.parts.value : decode(spec.stream ? '()' : spec.output, body)
        this.clock(spec.output, result)
        job.resolve(result)
      } catch (e) { job.reject(error('bad-result', e.message)) }
    }
  }

  watch(spec, param, then, failed, gap) {
    if (this.#closed) throw cancelled()
    const id = ++this.#next
    const body = encode(spec.input, param)
    this.send({ watch: { id, ...route(spec), body } })
    this.#watching.set(id, { spec, then, failed, gap })
    return () => this.unwatch(id)
  }

  unwatch(id) {
    if (this.#watching.delete(id)) this.send({ unwatch: { id } })
  }

  watchFailed({ watch: id, failure: problem, retrying }) {
    const watch = this.#watching.get(id)
    if (!watch) return
    if (!retrying) this.unwatch(id)
    this.watchError(watch, problem, { watch: id, retrying })
  }

  watchError(watch, problem, meta) {
    if (!watch.failed) return this.diagnostic(problem)
    const act = synced(watch.failed(problem, meta))
    if (act !== undefined) this.post(act)
  }

  gap(message, eventsMissed) {
    const watch = this.#watching.get(message.watch)
    if (!watch) return
    if (!watch.gap && !eventsMissed) return this.diagnostic({
      code: 'gap', message: `Watch ${message.watch} missed events ${message.from}..${message.to}`
    })
    if (watch.gap) {
      try {
        const act = synced(watch.gap({ ...message }))
        if (act !== undefined) this.post(act)
      } catch (e) { this.diagnostic(failure(e)) }
    }
    eventsMissed?.()
  }

  signal({ watch: id, seq, body }) {
    const watch = this.#watching.get(id)
    if (!watch) return
    let value
    try { value = decode(watch.spec.output, body) }
    catch (e) { this.watchError(watch, failure(e), { watch: id }); return }
    this.clock(watch.spec.output, value)
    const act = synced(watch.then(value, { watch: id, seq }))
    if (act !== undefined) this.post(act, seq)
  }

  publish(target, value, during) {
    let spec = target, param, hasParam = false
    if (Array.isArray(target)) {
      if (target.length !== 2) throw error('bad-params', 'Expected [signal, param]')
      ;[spec, param] = target
      hasParam = true
    } else if (target && typeof target === 'object' && Object.hasOwn(target, 'param')) {
      param = target.param
      hasParam = true
    }
    if (!spec || typeof spec !== 'object' || typeof spec.service !== 'string' || typeof spec.signal !== 'string'
      || (spec.kind !== 'state' && spec.kind !== 'event')) {
      throw error('bad-params', 'Invalid signal')
    }
    if (spec.input !== '()' && !hasParam) {
      throw error('bad-params', 'Missing parameter for filtered signal')
    }
    let encodedParam, body
    try {
      encodedParam = encode(spec.input, param)
      body = encode(spec.output, value)
    } catch (e) {
      if (e?.code) throw e
      throw error('bad-params', e.message)
    }
    this.send({
      publish: {
        ...route(spec),
        ...(encodedParam !== null && { param: encodedParam }),
        body,
        ...cause(during)
      }
    })
  }

  dispose() {
    this.#closed = true
    for (const id of this.#serving.keys()) this.cancel(id)
    for (const job of this.#pending.values()) {
      job.finish()
      job.reject(cancelled())
    }
    this.#watching.clear()
    this.#providers.clear()
  }
}

export function settingsWriter(cx) {
  return changes => {
    const patch = { set: {}, clear: [], seen: {} }
    for (const [key, value] of Object.entries(changes)) {
      if (value === null) patch.clear.push(key)
      else patch.set[key] = value
      if (Object.hasOwn(cx.env.settings, key)) patch.seen[key] = cx.env.settings[key]
    }
    return cx.service(OwnSettingsV1).patch(patch)
  }
}

export function blobs(cx) {
  const blob = cx.service(BlobV1).methods
  return {
    release: id => blob.release({ id }),
    async withOwned(ids, work) {
      const held = new Set(ids)
      try { return await work() }
      finally {
        for (const id of held) {
          try { await blob.release({ id }) }
          catch (e) { console.warn('Could not release blob', e.code) }
        }
      }
    },
    async read(source, { release = false, limit = 64n << 20n, signal } = {}) {
      function check(length) {
        if (signal?.aborted || cx.signal.aborted) throw cancelled()
        if (length > limit) throw error('too-large', 'Blob exceeds read limit')
      }
      const inline = source instanceof Uint8Array ? source : source.bytes ?? source.inline
      if (inline instanceof Uint8Array) {
        check(BigInt(inline.byteLength))
        return inline
      }
      const id = source.blob
      try {
        check(0n)
        const total = await blob.size({ id }, { signal })
        check(total)
        const data = new Uint8Array(Number(total))
        let offset = 0n
        while (offset < total) {
          const length = total - offset < 524288n ? total - offset : 524288n
          const part = await blob.read({ id, offset, length }, { signal })
          check(total)
          if (!part.length || part.length > Number(length)) throw error('bad-result', 'Invalid blob piece')
          data.set(part, Number(offset))
          offset += BigInt(part.length)
        }
        return data
      } finally {
        if (release) {
          try { await blob.release({ id }) }
          catch (e) { console.warn('Could not release blob', e?.code) }
        }
      }
    }
  }
}
