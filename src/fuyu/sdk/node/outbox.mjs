import { failure, messageLimit, size, stringifyWire } from './codec.mjs'

export function createOutbox({ push, diagnostic, live, onDrained }) {
  const pending = []
  let retry, bytes = 0, missedSave = false

  function tryPush(frame) {
    try { push(frame) }
    catch (e) {
      if (e?.code === 'busy') return false
      diagnostic(failure(e))
    }
    return true
  }

  function flush() {
    while (pending.length && live()) {
      const { frame, cost } = pending[0]
      if (!tryPush(frame)) {
        retry = setTimeout(flush, 20)
        return
      }
      pending.shift()
      bytes -= cost
    }
    retry = undefined
    if (missedSave && live()) {
      missedSave = false
      onDrained()
    }
  }

  function deliver(frame) {
    if (!pending.length && tryPush(frame)) return true
    const cost = size(stringifyWire(frame)) + 1024
    if (bytes + cost > 2 * (messageLimit + 1024)) {
      diagnostic(failure('Pending Node messages exceed 8 MiB', 'busy'))
      return false
    }
    pending.push({ frame, cost })
    bytes += cost
    retry ??= setTimeout(flush, 20)
    return true
  }

  function dropStale(batch) {
    const hasState = batch.some(m => m.state), hasMemory = batch.some(m => m.memory)
    if (!pending.length || (!hasState && !hasMemory)) return
    for (let i = pending.length - 1; i >= 0; i--) {
      const next = pending[i].frame.filter(m => !(hasState && m.state) && !(hasMemory && m.memory))
      if (next.length === pending[i].frame.length) continue
      bytes -= pending[i].cost
      if (!next.length) pending.splice(i, 1)
      else {
        const cost = size(stringifyWire(next)) + 1024
        pending[i] = { frame: next, cost }
        bytes += cost
      }
    }
    if (!pending.length && !missedSave) {
      clearTimeout(retry)
      retry = undefined
    }
  }

  function clear() {
    clearTimeout(retry)
    retry = undefined
    pending.length = 0
    bytes = 0
    missedSave = false
  }

  return {
    deliver,
    dropStale,
    hasMemory: () => pending.some(item => item.frame.some(m => m.memory)),
    waiting: () => missedSave,
    markMissed() {
      missedSave = true
      if (live()) retry ??= setTimeout(flush, 20)
    },
    clear
  }
}
