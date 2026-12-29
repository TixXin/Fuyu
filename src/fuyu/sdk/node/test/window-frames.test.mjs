import assert from 'node:assert/strict'
import test from 'node:test'
import { action, definePlugin, page, points, protocol, surface, view } from '@fuyu-app/plugin'

const win = id => surface(points.Window, id)
const a = win('detail#a')
const b = win('detail#b')
const wide = { width: 960, height: 64, dark: false }
const narrow = { width: 48, height: 720, dark: true }
const strip = { width: 160, height: 32, dark: true }
const empty = { width: 0, height: 0, dark: false }
const render = (id, surface, frame) => ({ render: { id, surface, frame } })
const rows = (id, surface) => ({ rows: { id, surface, list: 'items', from: 0, to: 10 } })
const click = (surface, name = 'click') => ({ act: { surface, act: { action: action(name) } } })
const show = surface => ({ visible: { surface, visible: true } })
const hide = surface => ({ visible: { surface, visible: false } })
const close = (surface, why) => ({ closed: { surface, why } })
const card = (instance, frame, revision) => ({
  ...frame, widget: { instance, place: 'desktop', size: 'm', config: { label: instance }, revision }
})

function probe(t, hooks = {}) {
  const seen = [], problems = []
  const plugin = definePlugin({
    initial: () => null,
    view(_, s, env) {
      seen.push(['view', s, env.frame])
      return view.text('详情')
    },
    rows(_, s, _list, _from, _to, env) {
      seen.push(['rows', s, env.frame])
      return []
    },
    act(_, name, cx) {
      seen.push([name, cx.surface, cx.env.frame])
      if (name === 'redraw') cx.redraw()
      if (name === 'defer') cx.post('later')
    },
    visible(_, s, visible, cx) {
      seen.push([visible ? 'show' : 'hide', s, cx.env.frame, cx.env.isVisible(s)])
    },
    bannerClosed(_, id, why, cx) {
      seen.push(['closed', id, why, cx.env.frame])
    },
    ...hooks
  })
  function start() {
    const app = plugin.createRuntime({ diagnostic: problem => problems.push(problem) })
    t.after(() => {
      app.dispose()
      assert.deepEqual(problems, [])
    })
    function turn(...batch) {
      const out = app.turn(batch)
      for (const item of out) if (item.failed) problems.push(item.failed.failure)
      return out
    }
    turn({ start: { id: 1n, protocol, settings: {}, locale: 'zh-CN', data_dir: '', utc_offset_min: 480 } })
    return turn
  }
  return { turn: start(), start, seen, problems }
}

test('具名详情交错绘制，动作和列表只读自己的帧，延迟动作不借用窗口', t => {
  const { turn, seen } = probe(t)
  const taskbar = win('taskbar')
  turn(render(2n, a, wide), render(3n, b, narrow), click(a), rows(4n, b), click(taskbar))
  turn(show(a), show(b), render(5n, taskbar, strip), rows(6n, a), click(b, 'defer'))
  assert.deepEqual(turn(click(a, 'redraw')), [{ changed: { surface: a } }])
  assert.deepEqual(seen, [
    ['view', a, wide], ['view', b, narrow], ['click', a, wide], ['rows', b, narrow], ['click', taskbar, empty],
    ['show', a, wide, true], ['show', b, narrow, true], ['view', taskbar, strip], ['rows', a, wide],
    ['defer', b, narrow], ['later', undefined, empty], ['redraw', a, wide]
  ])
})

test('只收到关闭时释放对应帧，同名岛页、窗口和横幅互不影响', t => {
  const { turn, seen } = probe(t)
  const menu = win('menu'), island = page('menu'), banner = surface(points.Banner, 'menu')
  turn(render(2n, menu, wide), render(3n, island, narrow), show(banner), render(4n, banner, strip))
  seen.length = 0
  turn(close(menu, 'dismissed'), click(menu), rows(5n, menu), click(island), click(banner))
  turn(close(banner, 'handed-back'), click(banner), rows(6n, island))
  assert.deepEqual(seen, [
    ['closed', 'menu', 'dismissed', empty], ['click', menu, empty], ['rows', menu, empty],
    ['click', island, narrow], ['click', banner, strip],
    ['closed', 'menu', 'handed-back', empty], ['click', banner, empty], ['rows', island, narrow]
  ])
})

test('拒绝重开只保留仍可见的原窗，随后隐藏还能读到最后一帧', t => {
  const { turn, seen } = probe(t)
  turn(show(a), render(2n, a, wide), render(3n, b, narrow))
  seen.length = 0
  assert.deepEqual(turn(close(a, 'handed-back')), [{ changed: { surface: a } }])
  turn(close(b, 'handed-back'), click(b), rows(4n, a), hide(a), click(a))
  assert.deepEqual(seen, [
    ['closed', a.id, 'handed-back', empty], ['closed', b.id, 'handed-back', empty],
    ['click', b, empty], ['rows', a, wide], ['hide', a, wide, false], ['click', a, empty]
  ])
})

test('可见窗口单独收到普通关闭也清帧，关闭回调仍能只刷新另一扇窗', t => {
  const { turn, seen } = probe(t, {
    bannerClosed(_, id, why, cx) {
      seen.push([id, why, cx.surface, cx.env.frame])
      cx.onlyRowsChanged(b, 'items')
    }
  })
  turn(show(a), show(b), render(2n, a, wide), render(3n, b, narrow))
  seen.length = 0
  assert.deepEqual(turn(close(a, 'dismissed')), [{ changed: { surface: b, list: 'items' } }])
  turn(click(a), rows(4n, b))
  assert.deepEqual(seen, [
    [a.id, 'dismissed', undefined, empty], ['click', a, empty], ['rows', b, narrow]
  ])
})

test('先隐藏再关闭，同名重开在首帧前用默认值，重画只更新自己', t => {
  const { turn, seen } = probe(t)
  turn(show(a), show(b), render(2n, a, wide), render(3n, b, narrow))
  seen.length = 0
  turn(hide(a), rows(4n, a), close(a, 'withdrawn'), show(a), click(a), rows(5n, a))
  turn(render(6n, a, strip), click(b), click(a), hide(a), show(a), click(a))
  assert.deepEqual(seen, [
    ['hide', a, wide, false], ['rows', a, empty], ['closed', a.id, 'withdrawn', empty],
    ['show', a, empty, true], ['click', a, empty], ['rows', a, empty],
    ['view', a, strip], ['click', b, narrow], ['click', a, strip],
    ['hide', a, strip, false], ['show', a, empty, true], ['click', a, empty]
  ])
})

test('隐藏回调报错也要释放帧，隐藏期间重画后再关闭会清掉新帧', t => {
  const { turn, seen, problems } = probe(t, {
    visible(_, _s, visible, cx) {
      if (!visible) {
        seen.push(cx.env.frame)
        throw Error('隐藏失败')
      }
    }
  })
  turn(show(a), render(2n, a, wide))
  seen.length = 0
  turn(hide(a), click(a), render(3n, a, strip), rows(4n, a), close(a, 'handed-back'), click(a))
  assert.deepEqual(problems.splice(0), [{ code: 'bad-result', message: '隐藏失败' }])
  assert.deepEqual(seen, [
    wide, ['click', a, empty], ['view', a, strip], ['rows', a, strip],
    ['closed', a.id, 'handed-back', empty], ['click', a, empty]
  ])
})

test('未显示目标只留最近绘制的 128 份，读取不续期，宿主仍视为可见的侧栏不被挤掉', t => {
  const { turn, seen } = probe(t)
  const side = win('sidebar'), detail = i => win('detail#' + i)
  turn(render(2n, side, narrow), show(side), show(a), render(3n, a, wide), show(b))
  turn(...Array.from({ length: 128 }, (_, i) => render(BigInt(4 + i), detail(i), strip)))
  seen.length = 0
  turn(click(detail(0)), render(132n, detail(0), wide), rows(133n, detail(1)), render(134n, detail(128), narrow))
  turn(click(detail(1)), click(detail(2)), click(detail(0)), click(detail(128)))
  assert.deepEqual(seen, [
    ['click', detail(0), strip], ['view', detail(0), wide], ['rows', detail(1), strip], ['view', detail(128), narrow],
    ['click', detail(1), empty], ['click', detail(2), strip], ['click', detail(0), wide], ['click', detail(128), narrow]
  ])
  turn(...Array.from({ length: 256 }, (_, i) => render(BigInt(135 + i), detail(129 + i), strip)))
  seen.length = 0
  turn(click(detail(256)), click(detail(257)), click(side), rows(391n, a), click(b))
  assert.deepEqual(seen, [
    ['click', detail(256), empty], ['click', detail(257), strip],
    ['click', side, narrow], ['rows', a, wide], ['click', b, empty]
  ])
})

test('同名组件隐藏一份，另一份保留自己的配置、版本和定向刷新', t => {
  const { turn, seen, problems } = probe(t)
  const left = surface(points.Widget, 'meter', 'desktop/1')
  const right = surface(points.Widget, 'meter', 'desktop/2')
  const first = card(left.instance, wide, 3n), second = card(right.instance, narrow, 9n)
  turn(show(left), show(right), render(2n, left, first), render(3n, right, second))
  seen.length = 0
  turn(hide(left), click(left), show(left), rows(4n, left), rows(5n, right))
  assert.deepEqual(turn(click(right, 'redraw')), [{ changed: { surface: right } }])
  turn(render(6n, right, first), click(right))
  assert.deepEqual(problems.splice(0).map(p => p.code), ['bad-params'])
  assert.deepEqual(seen, [
    ['hide', left, first, false], ['click', left, empty], ['show', left, empty, true],
    ['rows', left, empty], ['rows', right, second], ['redraw', right, second], ['click', right, empty]
  ])
})

test('停止释放可见目标，重新启动同一插件不沿用可见帧或临时帧', t => {
  const disposed = []
  const { turn, start, seen } = probe(t, {
    start(_, cx) { cx.onDispose(() => disposed.push(cx.env.isVisible(a))) }
  })
  turn(show(a), render(2n, a, wide), render(3n, b, narrow))
  assert.deepEqual(turn({ stop: { id: 4n } }), [{ done: { id: 4n, body: null } }])
  assert.deepEqual(disposed, [false])
  seen.length = 0
  const next = start()
  assert.deepEqual(next(click(a), click(b)), [])
  assert.deepEqual(seen, [['click', a, empty], ['click', b, empty]])
})
