import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { checkView, view } from '../../../index.mjs'

const source = readFileSync(new URL('../src/index.ts', import.meta.url), 'utf8')
const shapes = [...source.matchAll(/asset: '([^']+)', ratio: ([\d /]+)/g)]

test('每种图的比例和文件里写的宽高一样', () => {
  assert.equal(shapes.length, 5)
  for (const [, asset, ratio] of shapes) {
    const svg = readFileSync(new URL('../' + asset, import.meta.url), 'utf8')
    const [, width, height] = svg.match(/width="(\d+)" height="(\d+)"/)
    const [a, b = '1'] = ratio.split('/')
    assert.ok(Math.abs(width / height - a / b) < 0.01, asset)
  }
})

test('配色、动效和瀑布流都能过检查', () => {
  checkView(view.column([
    view.list({ id: 'photos', total: 500, ratios: Array(500).fill(1.5), cells: { look: 'waterfall', columns: { least: 130 } } })
  ], { colors: { base: view.color('#fff7ed', '#1c1310') }, motion: { enter: { opacity: 0 }, stagger: 60 } }))
})
