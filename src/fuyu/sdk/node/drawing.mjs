import { size } from './codec.mjs'

const check = (ok, what) => { if (!ok) throw TypeError('Invalid ' + what) }
const point = xy => xy.every(n => Math.abs(n) <= 4096)
const rect = ([x, y, w, h]) => point([x, y, w, h]) && w > 0 && h > 0

export function canvas(p) {
  check(p.width && p.height && p.width <= 4096 && p.height <= 4096 && p.ops.length <= 512, 'canvas')
  for (const t of p.tints ?? []) check(t.from <= t.until && t.until <= p.ops.length, 'tint')
  if (p.motion) check(p.motion.millis && point(p.motion.from) && point(p.motion.to), 'motion')
  let clips = 0, points = 0, images = 0
  for (const op of p.ops) {
    if (op.area) check(rect(op.area), 'area')
    switch (op.kind) {
      case 'line': check(point(op.from) && point(op.to) && op.width > 0 && op.width <= 128, 'line'); break
      case 'circle': check(point(op.center) && op.radius > 0 && op.radius <= 4096, 'circle'); break
      case 'path':
        points += op.points.length
        check(points <= 4096 && op.points.length >= (op.width ? 2 : 3) && op.width >= 0 && op.width <= 128 && op.points.every(point), 'path')
        break
      case 'text': check(point(op.at) && op.size >= 1 && op.size <= 256 && size(op.text) <= 1024 && !/[\r\n]/.test(op.text), 'text'); break
      case 'image': check(++images <= 16 && op.asset.trim() && !op.asset.includes('://') && !op.asset.startsWith('qr:'), 'image'); break
      case 'clip': check(++clips <= 8, 'clip'); break
      case 'restore': check(--clips >= 0, 'restore'); break
    }
  }
  check(!clips, 'clip')
}

export function chat(p) {
  const turns = p.turns ?? []
  check(p.id.trim() && turns.length <= 200, 'chat')
  if (p.append) {
    const a = p.append
    check(!turns.length && !p.seq && !p.writing && a.turn.trim() && a.seq && size(a.text) <= 8192 && (a.text || a.done), 'chat append')
    return
  }
  let count = 0
  const ids = new Set()
  for (const t of turns) {
    count += t.blocks.length
    check(t.id.trim() && t.author.trim() && t.blocks.length && count <= 500 && !ids.has(t.id), 'turn')
    ids.add(t.id)
    for (const { tool } of t.blocks) {
      if (tool) check(tool.name.trim() && size(tool.output) <= 8192, 'tool')
    }
  }
  const tail = turns.at(-1)?.blocks.at(-1)
  if (p.writing) check(tail && ['text', 'thinking', 'code'].some(k => Object.hasOwn(tail, k)), 'chat tail')
}

export function sprite(p) {
  const [w, h] = p.cell
  check(p.atlas.trim() && !p.atlas.includes('://') && !p.atlas.startsWith('qr:') && p.action.trim(), 'sprite')
  check(w && h && w <= 2048 && h <= 2048 && (p.height ?? 0) <= 2048 && (p.height ?? 0) * w <= 4096 * h, 'cell')
  check(p.frames.length && p.frames.length <= 256, 'frames')
  for (const f of p.frames) {
    check(f.millis >= 20 && (f.column + 1) * w <= 8192 && (f.row + 1) * h <= 8192, 'frame')
  }
}
