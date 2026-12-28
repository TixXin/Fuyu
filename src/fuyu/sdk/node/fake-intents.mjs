import { isDeepStrictEqual } from 'node:util'
import { error } from './codec.mjs'

const declaration = ({ plugin, command, kind }) => JSON.stringify([plugin, command, kind])

function checkCount(kind, count) {
  if (count < 1 || count > (kind === 'files' ? 256 : 1)) throw error('bad-params', 'Invalid count')
}

function payloadQuery(payload) {
  const [kind] = Object.keys(payload)
  const count = kind === 'files' ? payload.files.length : 1
  if ((kind === 'files' && payload.files.includes('')) ||
    (kind === 'url' && !/^[a-zA-Z][a-zA-Z0-9+.-]*:[^\s\p{Cc}]+$/u.test(payload.url))) {
    throw error('bad-params', 'Invalid payload')
  }
  checkCount(kind, count)
  return { kind, count }
}

export class FakeIntents {
  #nextTicket
  #targets = []
  #disabled = new Set()
  #pending = new Map()

  constructor(nextTicket) {
    this.#nextTicket = nextTicket
  }

  get targets() {
    this.#observe(this.#targets)
    return this.#targets
  }

  set(targets) {
    this.#observe(this.#targets)
    this.#observe(targets)
    this.#targets = targets
  }

  reinstall(plugin) {
    this.#observe(this.#targets)
    this.#forget(plugin)
  }

  setEnabled(plugin, enabled) {
    this.#observe(this.#targets)
    if (enabled) this.#disabled.delete(plugin)
    else if (!this.#disabled.has(plugin)) {
      this.#disabled.add(plugin)
      this.#forget(plugin)
    }
  }

  #forget(plugin) {
    this.#pending.delete(plugin)
    this.#invalidate(candidate => candidate.target.plugin === plugin)
  }

  #observe(targets) {
    if (!this.#pending.size) return
    const current = new Set(targets.map(declaration))
    this.#invalidate(candidate => !current.has(candidate.key))
  }

  #invalidate(gone) {
    for (const [owner, groups] of this.#pending) {
      for (const [ticket, { candidates }] of groups) {
        for (const candidate of candidates) candidate.gone ||= gone(candidate)
        if (candidates.every(candidate => candidate.gone)) groups.delete(ticket)
      }
      if (!groups.size) this.#pending.delete(owner)
    }
  }

  find(path, { kind, count }) {
    this.#observe(this.#targets)
    checkCount(kind, count)
    const owner = path.at(-1) ?? ''
    if (this.#disabled.has(owner)) throw error('peer-gone', 'Sender is disabled')
    const matches = this.#targets.filter(t =>
      t.kind === kind && !this.#disabled.has(t.plugin) && !path.includes(t.plugin))
    if (!matches.length) return []

    const ticket = this.#nextTicket()
    const candidates = matches.map(t => ({
      target: { plugin: t.plugin, command: t.command, title: t.title, ticket },
      key: declaration(t),
      gone: false
    }))
    const groups = this.#pending.get(owner) ?? new Map()
    if (groups.size >= 32) groups.delete(groups.keys().next().value)
    groups.set(ticket, { kind, count, candidates })
    this.#pending.set(owner, groups)
    return candidates.map(({ target }) => ({ ...target }))
  }

  dispatch(path, { target, payload }) {
    this.#observe(this.#targets)
    const { kind, count } = payloadQuery(payload)
    const owner = path.at(-1) ?? ''
    const { ticket, plugin, command } = target
    const groups = this.#pending.get(owner)
    const offer = groups?.get(ticket)
    if (!offer) throw error('peer-gone', 'Expired choice')
    const chosen = offer.candidates.find(one => isDeepStrictEqual(one.target, target))
    if (!chosen || offer.kind !== kind || offer.count !== count) {
      throw error('bad-params', 'Wrong target or payload')
    }
    groups.delete(ticket)
    if (!groups.size) this.#pending.delete(owner)
    if (chosen.gone) throw error('peer-gone', 'Target went away')
    if (path.includes(plugin)) throw error('bad-params', 'Circular command')
    return { plugin, command }
  }
}
