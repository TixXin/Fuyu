import assert from 'node:assert/strict'
import test from 'node:test'
import { action, definePlugin, page, points, surface, view } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'

const a = surface(points.Window, 'dock', 'a')
const b = surface(points.Window, 'dock', 'b')
const wide = { width: 960, height: 64, dark: true }
const narrow = { width: 48, height: 720, dark: false }
const empty = { width: 0, height: 0, dark: false }
const fallback = { width: 400, height: 400, dark: false }
const close = (surface, why = 'dismissed') => ({ closed: { surface, why } })
const tree = view.column([
  view.button('打开', 'open'),
  view.list({
    id: 'apps', total: 1, takes: true, on_files: action('files'),
    rows: [{ id: 'editor', title: [{ text: '编辑器' }], on: action('edit') }]
  })
])

function probe(t, hooks = {}) {
  const seen = []
  const host = fake(definePlugin({
    initial: () => null,
    view(_, s, env) {
      seen.push(['view', s, env.frame])
      return tree
    },
    visible(_, s, shown, cx) {
      seen.push([shown ? 'show' : 'hide', s, cx.env.frame])
    },
    rows(_, s, _list, _from, _to, env) {
      seen.push(['rows', s, env.frame])
      return []
    },
    act(_, name, cx) {
      seen.push([name, cx.surface, cx.env.frame])
      cx.redraw()
    },
    ...hooks
  })).start()
  t.after(() => {
    host.stop()
    assert.deepEqual(host.problems, [])
  })
  return { host, seen }
}

test('只关 A 再打开，首帧前读零尺寸，点击重画用模拟默认值，B 和同名岛页不变', t => {
  const { host, seen } = probe(t)
  const island = surface(points.IslandPage, a.id, a.instance)
  host.show(a)
  host.show(b)
  host.render(a, narrow)
  host.send({ render: { id: 90, surface: a, frame: wide } })
  host.render(b, narrow)
  host.render(island, wide)
  seen.length = 0
  host.click(a, '打开')
  host.send(close(a))
  host.show(a)
  host.rows(a, 'apps', 0, 1)
  host.act(a, { action: action('read') })
  host.click(a, '打开')
  host.tap(b, 'editor')
  host.texts(island)
  assert.deepEqual(seen, [
    ['view', a, wide], ['open', a, wide],
    ['show', a, empty], ['rows', a, empty], ['read', a, empty],
    ['view', a, fallback], ['open', a, fallback],
    ['view', b, narrow], ['edit', b, narrow], ['view', island, wide]
  ])
})

test('拒绝重开只保留仍可见的那扇窗，同名未显示目标和可见岛页都清帧', t => {
  const { host, seen } = probe(t)
  const dock = surface(points.Window, 'dock')
  const island = page('dock')
  host.render(a, wide)
  host.show(a)
  host.show(island)
  for (const s of [dock, b, island]) host.render(s, narrow)
  for (const s of [a, dock, b, island]) host.send(close(s, 'handed-back'))
  seen.length = 0
  host.click(a, '打开')
  host.hide(a)
  for (const s of [dock, b, island, a]) host.render(s)
  assert.deepEqual(seen, [
    ['view', a, wide], ['open', a, wide], ['hide', a, wide],
    ['view', dock, fallback], ['view', b, fallback], ['view', island, fallback], ['view', a, fallback]
  ])
})

test('隐藏回调还能读旧帧，回调抛错也释放，随后关闭清掉隐藏期间的新帧', t => {
  const { host, seen } = probe(t, {
    visible(_, s, shown, cx) {
      if (!shown) {
        seen.push(['hide', s, cx.env.frame])
        throw Error('隐藏失败')
      }
    },
    bannerClosed() { throw Error('关闭失败') }
  })
  host.show(a)
  host.render(a, wide)
  seen.length = 0
  host.hide(a)
  host.render(a)
  host.render(a, narrow)
  host.send(close(a, 'handed-back'))
  host.show(a)
  host.dropFilesOn(a, 'apps', 'editor', ['/tmp/a'])
  assert.deepEqual(seen, [
    ['hide', a, wide], ['view', a, fallback], ['view', a, narrow],
    ['view', a, fallback], ['files', a, fallback]
  ])
  assert.deepEqual(host.problems.splice(0).map(p => p.message), ['隐藏失败', '关闭失败'])
})

test('同号桌面和首页分开记帧，重画保留配置快照和 bigint 修订号', t => {
  const { host, seen } = probe(t)
  const desk = surface(points.Widget, 'meter', 'desktop/1')
  const home = surface(points.Widget, 'meter', '1')
  const card = (s, place, revision) => ({
    ...wide, widget: { instance: s.instance, place, size: 'm', config: { unit: 'C' }, revision }
  })
  const max = 18446744073709551615n
  const first = card(desk, 'desktop', 7)
  const second = card(home, 'home', max)
  host.show(desk)
  host.show(home)
  host.send({ render: { id: max, surface: desk, frame: first } })
  host.render(home, second)
  first.widget.config.unit = 'F'
  seen.length = 0
  host.render(desk)
  host.send(close(desk, 'handed-back'))
  host.takeChanged()
  host.click(home, '打开')
  host.render(desk)
  assert.deepEqual(seen, [
    ['view', desk, card(desk, 'desktop', 7n)],
    ['view', home, second], ['open', home, second], ['view', desk, fallback]
  ])
  assert.deepEqual(host.takeChanged(), [{ surface: home }])
})

test('第 129 个未显示目标挤掉最早画的帧，取行不续期，控件重画续期，可见窗保留', t => {
  const { host, seen } = probe(t)
  const detail = i => surface(points.Window, 'detail#' + i)
  host.render(a, wide)
  host.show(a)
  host.show(b)
  host.render(b, narrow)
  host.show(page())
  for (let i = 0; i < 128; i++) host.render(detail(i), wide)
  seen.length = 0
  host.click(detail(0), '打开')
  host.rows(detail(1), 'apps', 0, 1)
  host.render(detail(128), narrow)
  host.rows(detail(1), 'apps', 0, 1)
  for (const s of [detail(2), detail(0), detail(128), detail(1), a, b]) host.render(s)
  assert.deepEqual(seen, [
    ['view', detail(0), wide], ['open', detail(0), wide], ['rows', detail(1), wide],
    ['view', detail(128), narrow], ['rows', detail(1), empty],
    ['view', detail(2), wide], ['view', detail(0), wide], ['view', detail(128), narrow],
    ['view', detail(1), fallback], ['view', a, wide], ['view', b, narrow]
  ])
})

test('错目标、坏帧和画面回调失败都不能给下一次重画提供帧', t => {
  const { host, seen } = probe(t, {
    view(_, s, env) {
      if (env.frame.width === 999) throw Error('绘制失败')
      seen.push([s, env.frame])
      return tree
    }
  })
  const widget = { instance: 'b', place: 'desktop', size: 'm', revision: 2n }
  host.render(b, narrow)
  for (const [bad, failure] of [
    [{ ...wide, widget }, { code: 'bad-params' }],
    [{ ...wide, height: -1 }, { code: 'unsupported' }],
    [{ ...wide, width: 999 }, { message: '绘制失败' }]
  ]) {
    host.render(a, wide)
    seen.length = 0
    assert.throws(() => host.render(a, bad), failure)
    host.render(a)
    host.render(b)
    assert.deepEqual(seen, [[a, fallback], [b, narrow]])
  }
})

test('重复启动失败不误清，停止后新宿主不沿用可见帧或未显示帧', () => {
  const seen = []
  const plugin = definePlugin({
    initial: () => null,
    view(_, s, env) {
      seen.push([s, env.frame])
      return tree
    }
  })
  const host = fake(plugin).start()
  host.show(a)
  host.render(a, wide)
  host.render(b, narrow)
  seen.length = 0
  assert.throws(() => host.start(), { code: 'unsupported' })
  host.send(close(a, 'handed-back'))
  host.render(a)
  host.render(b)
  const saved = host.stop()
  assert.throws(() => host.stop())
  assert.throws(() => host.start())
  const next = fake(plugin).state(saved).start()
  next.render(a)
  next.render(b)
  next.stop()
  assert.deepEqual(seen, [[a, wide], [b, narrow], [a, fallback], [b, fallback]])
})
