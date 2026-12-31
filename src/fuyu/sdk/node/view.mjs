import { canvas, chat, sprite } from './drawing.mjs'
import { nodes, points } from './generated/services.mjs'
import { encode, error, json, size, stringifyWire } from './codec.mjs'

export const page = (id = 'main') => ({ point: points.IslandPage, id })
export const surface = (point, id, instance) => instance == null ? { point, id } : { point, id, instance }
export const action = value => stringifyWire(json(value, false))
const shade = value => {
  const digits = typeof value === 'string' ? /^#?([0-9a-f]{6})$/i.exec(value)?.[1] : undefined
  if (digits) return Number.parseInt(digits, 16)
  if (Number.isInteger(value) && value >= 0 && value <= 0xffffff) return value
  throw TypeError('Write a color as #rrggbb')
}
export const view = {
  ...Object.fromEntries(Object.entries(nodes).map(([name, key]) => [name, props => ({ [key]: props })])),
  action,
  color: (light, dark) => dark == null ? { light: shade(light) } : { light: shade(light), dark: shade(dark) },
  qr: (text, name, props) => ({ image: { ...props, name, asset: 'qr:' + text, fit: 'contain', ratio: 1, radius: 'small' } }),
  column: (children, props) => ({ stack: { ...props, children } }),
  row: (children, props) => ({ stack: { ...props, across: true, children } }),
  text: (text, props) => ({ text: typeof text === 'string' ? { ...props, spans: [{ text }] } : text }),
  button: (label, act, props) => ({ button: typeof label === 'string' ? { ...props, label, on: action(act) } : label })
}

const stateful = new Set(['chat', 'input', 'textarea', 'form', 'list', 'table', 'timeline', 'viewer', 'popover', 'toast', 'preview'])
const named = new Set(['chat', 'choice', 'select', 'slider', 'textarea', 'input', 'viewer', 'image', 'popover', 'calendar', 'chart', 'canvas', 'sprite', 'timed-text', 'preview'])
const required = (ok, reason) => { if (!ok) throw TypeError(reason) }
function add(set, id) {
  required(!set.has(id), 'Duplicate id: ' + id)
  set.add(id)
}
function unique(items = []) {
  const set = new Set()
  for (const item of items) add(set, item.id)
}
const blank = text => text && !text.trim()
const namedOptions = options => required(options.every(item => item.label.trim()), 'Unnamed option')
function button(b) {
  required((b.name || b.label)?.trim() && !blank(b.confirm), 'Unnamed button')
}
function menu(m, depth = 1, ids = new Set()) {
  required(!blank(m.name) && !blank(m.label), 'Unnamed menu')
  required(depth <= 12, 'Menu too deep')
  for (const group of m.groups) {
    for (const item of group.items) {
      required(item.label.trim(), 'Unnamed menu item')
      add(ids, item.id)
      required(ids.size <= 100, 'Too many menu items')
      menu({ groups: item.inside ?? [] }, depth + 1, ids)
    }
  }
}

function columns(grid) {
  if (grid?.count !== undefined) required(grid.count >= 1 && grid.count <= 32, 'Invalid grid columns')
  if (grid?.least !== undefined) {
    const width = Math.fround(grid.least)
    required(Number.isFinite(width) && width > 0, 'Invalid grid width')
  }
}

function timed({ playhead, lines = [] }) {
  function millis(value) {
    if (value != null) required(value <= 9007199254740991n, 'Invalid time')
  }
  millis(playhead.at)
  millis(playhead.walking?.at)
  millis(playhead.walking?.millis)
  for (const line of lines) {
    millis(line.from)
    millis(line.until)
    for (const word of line.words ?? []) {
      millis(word.from)
      millis(word.until)
    }
  }
}

function check(value, rows) {
  let count = 0
  const ids = new Set(), toasts = new Set()
  const countOne = () => required(++count <= 500, 'Too many nodes')
  function row(r, depth, selectable = false) {
    countOne()
    if (selectable || r.on || r.on_double || r.children?.length || r.inside?.length) {
      required(r.title.some(s => s.text.trim()), 'Unnamed row')
    }
    for (const child of [r.lead, ...(r.meta ?? []), r.extra, ...(r.trail ?? []), ...(r.below ?? []), ...(r.children ?? []), ...(r.inside ?? [])]) {
      walk(child, depth + 1, true)
    }
    r.buttons?.forEach(button)
    if (r.menu) menu(r.menu)
  }
  function walk(n, depth, inRow = false, restricted = false) {
    if (!n) return
    required(depth <= 12, 'Tree too deep')
    countOne()
    const [[kind, p]] = Object.entries(n)
    const next = child => walk(child, depth + 1, inRow, restricted)
    if (restricted) required(!stateful.has(kind), 'Unexpected ' + kind + ' in preview or table cell')
    if (inRow) required(!['chat', 'list', 'table', 'timeline', 'toast'].includes(kind), 'Unexpected ' + kind + ' in row')
    if (named.has(kind)) required(p.name?.trim(), 'Unnamed ' + kind)
    if (['chat', 'table', 'timeline', 'list'].includes(kind)) add(ids, p.id)
    switch (kind) {
      case 'chat': chat(p); break
      case 'image': {
        if (p.asset.startsWith('qr:')) required(p.asset.length > 3 && size(p.asset.slice(3)) <= 2048, 'Invalid QR text')
        else if (p.asset.includes('://')) {
          const address = p.asset.slice(8)
          const host = address.split(/[/?#]/, 1)[0]
          required(p.asset.startsWith('https://') && size(p.asset) <= 4096 && host && !host.includes('@') && !/[\\\r\n\t ]/.test(address), 'Invalid image URL')
        }
        break
      }
      case 'sprite': sprite(p); break
      case 'canvas': canvas(p); break
      case 'timed-text': timed(p); break
      case 'chart': {
        const series = p.series ?? []
        const longest = series.reduce((n, s) => Math.max(n, s.values.length), 0)
        required(series.length <= 32 && longest <= 16384 && series.length * longest <= 32768, 'Chart too large')
        break
      }
      case 'stack':
        required(!p.on || p.name?.trim(), 'Unnamed stack')
        required(p.open == null || p.title?.trim(), 'Unnamed stack title')
        p.children.forEach(next)
        break
      case 'button': button(p); break
      case 'empty': if (p.action) button(p.action); break
      case 'toggle': required(p.label.trim(), 'Unnamed toggle'); break
      case 'choice': case 'select': namedOptions(p.options); unique(p.options); break
      case 'tabs':
        required(!blank(p.name), 'Unnamed tabs')
        namedOptions(p.items)
        unique(p.items)
        break
      case 'input': case 'textarea':
        add(ids, p.key)
        next(p.before)
        next(p.after)
        break
      case 'form': {
        const keys = new Set()
        for (const field of p.sections.flatMap(section => section.rows)) {
          countOne()
          add(keys, field.key)
          required(field.title.trim(), 'Unnamed field')
          const { list, button, choice, multi, select, switches } = field.control
          if (list) {
            const length = Math.max(list.items.length, Array.isArray(field.default) ? field.default.length : 0)
            required(length <= 100, 'Too many form items')
            for (let i = 0; i < length; i++) countOne()
          }
          if (button) required(button.label.trim(), 'Unnamed form button')
          const options = choice ?? multi ?? select ?? switches
          if (options) namedOptions(options.options)
        }
        break
      }
      case 'list':
        required(p.total <= 100000, 'Too many rows')
        columns(p.cells?.columns)
        required((p.ratios?.length ?? 0) <= 5000 && (p.cells?.look !== 'waterfall' || p.total <= 5000 && !p.groups?.length), 'Invalid waterfall')
        required(!p.groups?.some(g => !g.title.trim()), 'Unnamed list group')
        unique(p.groups)
        unique(p.rows)
        p.rows?.forEach(r => row(r, depth + 1, (p.selection ?? 'none') !== 'none'))
        next(p.empty)
        break
      case 'menu': menu(p); break
      case 'popover': next(p.trigger); next(p.content); break
      case 'toast': add(toasts, p.id); required(p.text.trim() && !blank(p.label), 'Unnamed toast'); break
      case 'table':
        required((p.rows?.length ?? 0) <= 1000, 'Too many table rows')
        required(p.columns.every(c => c.title.trim()), 'Unnamed column')
        for (const r of p.rows ?? []) {
          if (p.on_pick || r.on) required(r.cells[0]?.text?.trim(), 'Unnamed table row')
        }
        unique(p.columns)
        unique(p.rows)
        for (const cell of [...(p.rows ?? []).flatMap(r => r.cells), ...(p.totals ?? [])]) walk(cell.node, depth + 1, false, true)
        next(p.empty)
        break
      case 'timeline':
        unique(p.moments)
        p.moments?.forEach(r => row(r, depth + 1))
        next(p.empty)
        break
      case 'preview': walk(p.content, depth + 1, false, true); break
    }
  }
  if (rows) {
    required(value.rows.length <= 60, 'Too many rows per request')
    unique(value.rows)
    value.rows.forEach(r => row(r, 1))
  } else walk(value, 1)
  if (size(stringifyWire(value)) > 256 * 1024) throw error('too-large', 'View exceeds 256 KiB')
  return value
}

export const checkView = node => check(encode('view.Node', node), false)
export const checkRows = (from, rows) => check(encode('view.Rows', { from, rows }), true)
