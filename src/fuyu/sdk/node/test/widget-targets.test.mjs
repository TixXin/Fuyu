import assert from 'node:assert/strict'
import test from 'node:test'
import { TimerV1, action, definePlugin, page, parseWire, points, protocol, stringifyWire, surface, view } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'

const meter = surface(points.Widget, 'meter')
const a = surface(points.Widget, 'meter', 'desktop/1')
const b = surface(points.Widget, 'meter', 'desktop/2')
const home = surface(points.Widget, 'meter', '1')
const empty = surface(points.Widget, 'meter', '')
const win = surface(points.Window, 'meter')
const named = surface(points.Window, 'meter#two')
const island = page('meter')
const plugin = { initial: () => null, view: () => view.text('仪表') }
const show = surface => ({ visible: { surface, visible: true } })
const click = (surface, name) => ({ act: { surface, act: { action: action(name) } } })
const full = surface => ({ changed: { surface } })
const rows = (surface, list = 'samples') => ({ changed: { surface, list } })

function start(t, act, shown = [a, b, home]) {
  const problems = []
  const app = definePlugin({ ...plugin, act }).createRuntime({ diagnostic: p => problems.push(p) })
  t.after(() => {
    app.dispose()
    assert.deepEqual(problems, [])
  })
  const turn = (...batch) => parseWire(app.turnJson(stringifyWire(batch)))
  assert.deepEqual(turn(
    { start: { id: 1n, protocol, settings: {}, locale: 'zh-CN', data_dir: '', utc_offset_min: 480 } },
    ...shown.map(show)
  ), [{ done: { id: 1, body: { serves: [] } } }])
  return turn
}

test('两张桌面卡和首页卡共用声明，省略目标或实例只刷当前卡，完整目标能联动', t => {
  const turn = start(t, (_, name, cx) => {
    if (name === 'self') cx.redraw()
    if (name === 'draw') cx.redraw(meter)
    if (name === 'list') cx.onlyRowsChanged({ ...meter, instance: null }, 'samples')
    if (name === 'pair') {
      cx.redraw(b)
      cx.redraw(meter)
      cx.redraw(b)
    }
  })
  for (const s of [a, b, home]) {
    assert.deepEqual(turn(click(s, 'self')), [full(s)])
    assert.deepEqual(turn(click(s, 'draw')), [full(s)])
    assert.deepEqual(turn(click(s, 'list')), [rows(s)])
  }
  assert.deepEqual(turn(click(a, 'pair')), [full(b), full(a)])
})

test('同名窗和岛页按完整 id 刷新，不给其他接入点或其他组件补实例', t => {
  const other = surface(points.Widget, 'other')
  const turn = start(t, (_, name, cx) => {
    if (name === 'draw') cx.redraw(meter)
    if (name === 'list') cx.onlyRowsChanged(meter, 'samples')
    if (name === 'other') cx.redraw(other)
    if (name === 'plain') {
      cx.redraw(win)
      cx.onlyRowsChanged(named, 'samples')
      cx.redraw(island)
    }
  }, [a, win, named, island])
  assert.deepEqual(turn(click(a, 'plain')), [full(win), rows(named), full(island)])
  assert.deepEqual(turn(click(win, 'draw'), click(island, 'list'), click(a, 'other')), [])
  assert.deepEqual(turn(click(surface(points.Banner, 'meter', 'notice'), 'draw')), [])
})

test('显式空实例不借用当前卡，当前卡缺实例时也不能改成默认全刷', t => {
  const turn = start(t, (_, name, cx) => {
    if (name === 'draw') cx.redraw(empty)
    if (name === 'list') cx.onlyRowsChanged(empty, 'samples')
    if (name === 'self') cx.redraw()
    if (name === 'declared') cx.onlyRowsChanged(meter, 'samples')
  }, [a, b, empty, meter])
  assert.deepEqual(turn(click(a, 'draw'), click(b, 'list')), [])
  assert.deepEqual(turn(click(empty, 'self'), click(meter, 'self'), click(empty, 'declared')), [])
  assert.deepEqual(turn(click(a, 'shared')), [full(a), full(b)])
})

test('同批 A 整卡只覆盖自己的列表，后发动作缺实例不吞掉 B 的列表或触发全刷', t => {
  const turn = start(t, (_, name, cx) => {
    if (name === 'list') cx.onlyRowsChanged(meter, 'samples')
    if (name === 'mix') {
      cx.redraw()
      cx.onlyRowsChanged(b, 'samples')
      cx.post('later')
    }
    if (name === 'more') cx.onlyRowsChanged(b, 'totals')
    if (name === 'later') {
      cx.rowsChanged(meter, 'totals')
      cx.redraw(meter)
      cx.onlyRowsChanged(meter, 'samples')
    }
  })
  assert.deepEqual(turn(click(a, 'list'), click(a, 'mix'), click(a, 'list'), click(b, 'list'), click(a, 'more')), [
    full(a), rows(b), rows(b, 'totals')
  ])
})

test('旧 rowsChanged 只排除已刷列表的实例，缺实例时仍默认刷新可见界面', t => {
  const turn = start(t, (_, name, cx) => {
    if (name === 'rows') cx.rowsChanged(meter, 'samples')
    if (name === 'linked') cx.rowsChanged(b, 'samples')
  }, [a, b, home, win])
  assert.deepEqual(turn(click(a, 'rows')), [rows(a), full(b), full(home), full(win)])
  assert.deepEqual(turn(click(a, 'linked')), [rows(b), full(a), full(home), full(win)])
  assert.deepEqual(turn(click(win, 'rows')), [full(a), full(b), full(home), full(win)])
})

test('Fake 定时回调没有当前界面，只剩 B 可见也不猜目标，重开 A 后仍需完整目标', () => {
  const seen = []
  const host = fake(definePlugin({
    ...plugin,
    start(_, cx) { cx.watch(TimerV1.events.due, null, event => event.id) },
    act(_, name, cx) {
      seen.push([name, cx.surface])
      if (name === 'draw') cx.redraw(meter)
      if (name === 'list') cx.onlyRowsChanged(meter, 'samples')
      if (name === 'linked') cx.onlyRowsChanged(b, 'samples')
    }
  })).start()
  const fire = (id, seq) => {
    assert.equal(host.emit(TimerV1.events.due, { id, seq, dueMs: 10n, firedMs: 10n }), 1)
  }
  for (const s of [a, b, home]) host.show(s)
  host.hide(a)
  host.hide(home)
  fire('draw', 1n)
  fire('list', 2n)
  assert.deepEqual(host.takeChanged(), [])
  host.show(a)
  fire('list', 3n)
  fire('linked', 4n)
  assert.deepEqual(host.takeChanged(), [{ surface: b, list: 'samples' }])
  assert.deepEqual(seen, [['draw', undefined], ['list', undefined], ['list', undefined], ['linked', undefined]])
  assert.deepEqual(host.problems, [])
  host.stop()
})

test('等待中从 A 切到 B，回调只用保存的 A，重开后点击仍按当前卡刷新', async () => {
  const host = fake(definePlugin({
    ...plugin,
    act(_, name, cx) {
      if (name === 'wait') {
        const saved = cx.surface
        cx.run(cx.service(TimerV1).wait({ millis: 50n }), () => ({ saved }))
        cx.onlyRowsChanged(meter, 'samples')
      } else if (name === 'draw') cx.redraw(meter)
      else {
        cx.onlyRowsChanged(meter, 'samples')
        cx.redraw(name.saved)
      }
    }
  })).start()
  host.show(a)
  host.act(a, { action: action('wait') })
  host.hide(a)
  host.show(b)
  host.act(b, { action: action('draw') })
  assert.deepEqual(host.takeChanged(), [{ surface: a, list: 'samples' }, { surface: b }])
  const [wait] = host.calls()
  host.reply(wait.id, null)
  await host.settle()
  assert.deepEqual(host.takeChanged(), [{ surface: a }])
  host.show(a)
  host.act(a, { action: action('draw') })
  assert.deepEqual(host.takeChanged(), [{ surface: a }])
  assert.deepEqual(host.problems, [])
  host.stop()
})

test('没有当前界面时无参重画仍报错，跨卡可重画但不能代写配置', () => {
  const host = fake(definePlugin({
    ...plugin,
    command(_, _name, cx) { cx.redraw() },
    act(_, name, cx) {
      if (name === b.instance) cx.redraw(b)
      cx.updateWidget(name, 7n, { unit: 'F' })
    }
  })).start()
  host.show(a)
  host.show(b)
  assert.throws(() => host.command('draw'), { code: 'bad-params' })
  assert.deepEqual(host.send(click(a, a.instance)), [
    { 'widget.update': { instance: a.instance, expected_revision: 7n, patch: { unit: 'F' } } }
  ])
  assert.deepEqual(host.send(click(a, b.instance)), [full(b)])
  assert.deepEqual(host.problems.map(p => p.code), ['bad-params'])
  host.stop()
})

test('带实例号的设置页拿得到那张卡的配置，别的界面带组件帧仍然拒绝', () => {
  const seen = []
  const host = fake(definePlugin({
    ...plugin,
    view(_, surface, env) {
      seen.push([surface.instance, env.frame.widget?.config.city])
      return view.text('仪表')
    }
  })).start()
  const widget = { instance: a.instance, place: 'desktop', size: 's', config: { city: 'Lima' }, revision: 7n }
  const frame = { width: 388, height: 488, dark: false, widget }
  host.render(surface(points.Settings, 'meter', a.instance), frame)
  assert.deepEqual(seen.at(-1), [a.instance, 'Lima'])
  assert.throws(() => host.render(surface(points.Settings, 'meter', b.instance), frame), { code: 'bad-params' })
  assert.throws(() => host.render(surface(points.Window, 'meter', a.instance), frame), { code: 'bad-params' })
  host.stop()
})
