import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { action, checkView, view } from '@fuyu-app/plugin'

test('SDK 和主程序用同一组页面检查网格、列表和读屏名称', () => {
  const pages = JSON.parse(readFileSync(new URL('pages.json', import.meta.url), 'utf8'))
  for (const [valid, page] of pages) {
    if (valid) assert.deepEqual(checkView(page), page)
    else assert.throws(() => checkView(page), TypeError, JSON.stringify(page))
  }
  assert.throws(() => checkView(view.chart({ name: '图', series: Array(33).fill({ values: [] }) })), /Chart/)
  assert.throws(() => checkView(view.timedText({ name: '字', playhead: { at: 1n << 53n } })), /time/)
})

test('画布限制尺寸、指令、路径和裁剪层数', () => {
  const draw = (ops, width = 340) => checkView(view.canvas({ name: '日出', width, height: 120, ops, on: action('pick') }))
  const clip = { kind: 'clip', area: [0, 0, 300, 100] }
  const dot = { kind: 'circle', center: [90, 80], radius: 35, tone: 'warn' }
  assert.deepEqual(draw([clip, dot, { kind: 'restore' }]).canvas.ops[1], dot)
  assert.throws(() => draw([clip]), /clip/)
  assert.throws(() => draw([], 4097), /canvas/)
  assert.throws(() => draw(Array(513).fill(dot)), /canvas/)
  assert.throws(() => draw([{ kind: 'path', points: Array(4097).fill([1, 2]), width: 1, tone: 'good' }]), /path/)
})

test('对话只追加末段，拒绝混交和重复轮次', () => {
  const turn = { id: 'a', author: '助手', blocks: [{ text: '答' }] }
  const part = { turn: 'a', seq: 1, text: '案', done: true }
  const draw = p => checkView(view.chat({ id: 'ask', name: '问答', ...p }))
  assert.equal(draw({ append: part }).chat.append.text, '案')
  assert.throws(() => draw({ turns: [turn], append: part }), /append/)
  assert.throws(() => draw({ turns: [turn, turn] }), /turn/)
  assert.throws(() => draw({ turns: [{ ...turn, blocks: [{ error: '失败' }] }], writing: true }), /tail/)
})

test('二维码按字节计，网址不走包内路径', () => {
  assert.equal(checkView(view.qr('浮屿', '码')).image.asset, 'qr:浮屿')
  assert.throws(() => checkView(view.qr('码'.repeat(683), '码')), /QR/)
  const picture = asset => checkView(view.image({ asset, name: '图' }))
  assert.equal(picture('https://example.org/p.png').image.name, '图')
  assert.throws(() => picture('http://example.org/p.png'), /URL/)
})

test('雪碧图按格子边界和时长检查每一帧', () => {
  const draw = (row, millis) => checkView(view.sprite({
    name: '灯', atlas: 'blob:3', cell: [32, 32], action: 'idle', frames: [{ column: 1, row, millis }]
  }))
  assert.equal(draw(255, 20).sprite.action, 'idle')
  assert.throws(() => draw(256, 20), /frame/)
  assert.throws(() => draw(0, 19), /frame/)
})
