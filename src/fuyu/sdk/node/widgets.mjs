import { error } from './codec.mjs'
import { points } from './generated/services.mjs'

export const declarationKey = s => JSON.stringify([s.point, s.id])
export const keyOf = s => JSON.stringify([s.point, s.id, s.instance ?? null])
const sameDeclaration = (one, other) => one.point === other.point && one.id === other.id

function snapshot(surface, frame) {
  const widget = frame.widget
  if (!widget) return Object.freeze(frame)
  if (surface.point !== points.Widget || surface.instance !== widget.instance) {
    throw error('bad-params', 'Widget frame does not match its surface')
  }
  const config = Object.freeze(widget.config ?? {})
  return Object.freeze({ ...frame, widget: Object.freeze({ ...widget, config, revision: widget.revision ?? 0n }) })
}

function update(instance, expectedRevision, patch) {
  if (typeof instance !== 'string' || !instance) throw error('bad-params', 'Expected a widget instance')
  if (typeof expectedRevision !== 'bigint') throw error('bad-params', 'Expected a bigint revision')
  if (!patch || typeof patch !== 'object' || Array.isArray(patch) || Object.getOwnPropertySymbols(patch).length) {
    throw error('bad-params', 'Expected a widget settings patch')
  }
  const entries = Object.entries(patch)
  if (entries.length > 64 || entries.some(([key, value]) =>
    !key || !(value === null || typeof value === 'string' || typeof value === 'boolean' || Number.isFinite(value)))) {
    throw error('bad-params', 'Invalid widget settings patch')
  }
  return { 'widget.update': { instance, expected_revision: expectedRevision, patch } }
}

export class Surfaces {
  #frames = new Map()
  #visible = new Map()

  constructor(send, changed) {
    this.send = send
    this.changed = changed
  }

  isVisible(s) {
    if (this.#visible.has(keyOf(s))) return true
    if (s.instance != null) return false
    for (const one of this.#visible.values()) if (sameDeclaration(one, s)) return true
    return false
  }

  env(env, surface) {
    const frame = this.#frames.get(keyOf(surface)) ?? env.frame
    return { ...env, frame, widgetInstance: surface.instance ?? undefined }
  }

  render(env, surface, frame) {
    const key = keyOf(surface)
    this.#frames.delete(key)
    this.#frames.set(key, snapshot(surface, frame))
    return this.env(env, surface)
  }

  visible(env, surface, visible) {
    const key = keyOf(surface)
    const current = this.env(env, surface)
    if (visible) this.#visible.set(key, { ...surface })
    else {
      this.#visible.delete(key)
      this.#frames.delete(key)
    }
    return current
  }

  changes(current) {
    const partial = new Set()
    let targeted = false
    const target = s => current?.instance != null && s.instance == null && sameDeclaration(s, current) ? current : s
    const change = (surface, list) => {
      if (surface.point === points.Widget && (surface.instance == null || surface.instance === '')) return
      this.changed(surface, list)
      if (list !== undefined) partial.add(keyOf(surface))
    }
    const rowsChanged = (s, list) => change(target(s), list)
    const controls = {
      rowsChanged,
      onlyRowsChanged: (s, list) => {
        targeted = true
        rowsChanged(s, list)
      },
      edit: (s, key, edit) => this.send({ edit: { surface: target(s), key, edit } }),
      redraw: (s = current) => {
        if (!s) throw error('bad-params', 'Expected a surface to redraw')
        targeted = true
        change(target(s))
      },
      updateWidget: (instance, expectedRevision, patch) => {
        if (current?.instance != null && current.instance !== instance) {
          throw error('bad-params', 'Expected the current widget instance')
        }
        this.send(update(instance, expectedRevision, patch))
        targeted = true
      }
    }
    const refresh = () => {
      if (targeted) return
      for (const [key, s] of this.#visible) if (!partial.has(key)) change(s)
    }
    return { controls, refresh }
  }

  clear() {
    this.#visible.clear()
    this.#frames.clear()
  }
}
