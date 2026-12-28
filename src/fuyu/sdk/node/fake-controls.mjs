import { decode } from './codec.mjs'

function tryDecode(type, value) {
  try { return decode(type, value) }
  catch { return }
}

export function frameEvent(message) {
  if (!message?.start && !message?.stop && !message?.render && !message?.visible && !message?.closed) return
  const event = tryDecode('api.Inbound', message)
  if (event || !message.render || Object.keys(message).length !== 1) return event
  return { invalidRender: tryDecode('api.Surface', message.render.surface) }
}

export function* controls(value, location = {}) {
  if (!value || typeof value !== 'object') return
  for (const [kind, item] of Object.entries(value)) {
    if (!item || typeof item !== 'object') continue
    yield { kind, item, location }
    if (kind === 'buttons') {
      for (const b of item) yield { kind: 'button', item: b, location }
    } else if (kind === 'list' || kind === 'table') {
      for (const r of item.rows ?? []) {
        const at = { list: item.id, row: r.id }
        yield { kind: 'row', item: r, location: at }
        yield* controls(r, at)
      }
      yield* controls(item.empty, location)
    } else yield* controls(item, location)
  }
}
