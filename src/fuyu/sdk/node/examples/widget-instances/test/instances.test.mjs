import assert from 'node:assert/strict'
import test from 'node:test'
import { action, definePlugin, page, parseWire, points, stringifyWire, surface, view } from '../../../index.mjs'
import { fake } from '../../../fake.mjs'

const unit = surface(points.Widget, 'unit')
const left = surface(points.Widget, 'unit', 'desktop/1')
const right = surface(points.Widget, 'unit', 'desktop/2')
const home = surface(points.Widget, 'unit', '1')
const plain = page('unit')
const area = { width: 224, height: 98, dark: false }
const max = 18446744073709551615n
const frame = (s, value, revision) => ({
  ...area,
  widget: { instance: s.instance, place: s === home ? 'home' : 'desktop', size: 'm', config: { unit: value }, revision }
})
const read = env => env.frame.widget?.config.unit ?? 'legacy'
const plugin = {
  initial: () => null,
  view: (_, _s, env) => view.button(read(env), 'write'),
  act(_, name, cx) {
    const widget = cx.env.frame.widget
    if (name === 'write' && widget) cx.updateWidget(widget.instance, widget.revision, { unit: cx.value ?? null })
  }
}

test('两份桌面和首页交错取行、操作、关闭，普通页和新回调不借用配置', () => {
  const seen = []
  let isVisible
  const host = fake(definePlugin({
    ...plugin,
    start(_, cx) { isVisible = cx.env.isVisible },
    rows(_, _s, _list, _from, _to, env) {
      return [{ id: env.widgetInstance, title: [{ text: read(env) }] }]
    },
    visible(_, s, shown, cx) {
      seen.push([s.instance, shown, read(cx.env), cx.env.isVisible(s)])
    },
    command(_, _name, cx) { seen.push([cx.env.widgetInstance, read(cx.env)]) }
  })).start()
  for (const s of [left, right, home, plain]) host.show(s)
  seen.length = 0
  host.render(left, frame(left, 'C', max))
  host.render(right, frame(right, 'F', 2n))
  host.render(plain, area)
  host.render(home, frame(home, 'K', 3n))
  host.act(left, { action: action('write'), value: 'F' })
  assert.equal(host.rows(right, 'items', 0, 1)[0].title[0].text, 'F')
  host.click(right, 'F')
  assert.deepEqual(host.takeWidgetUpdates(), [
    { instance: left.instance, expected_revision: max, patch: { unit: 'F' } },
    { instance: right.instance, expected_revision: 2n, patch: { unit: null } }
  ])
  assert.deepEqual(host.takeChanged(), [])
  assert.deepEqual(host.texts(left), ['C'])
  assert.deepEqual(host.texts(plain), ['legacy'])
  assert.deepEqual(host.texts(home), ['K'])
  host.hide(left)
  assert.equal(isVisible(left), false)
  assert.equal(isVisible(right), true)
  assert.equal(isVisible(unit), true)
  host.command('read')
  assert.deepEqual(host.takeChanged(), [right, home, plain].map(surface => ({ surface })))
  host.show(left)
  assert.deepEqual(seen, [[left.instance, false, 'C', false], [undefined, 'legacy'], [left.instance, true, 'legacy', true]])
  assert.deepEqual(host.texts(left), ['legacy'])
  assert.deepEqual(host.texts(right), ['F'])
  host.stop()
  assert.equal(isVisible(unit), false)
  assert.deepEqual(host.problems, [])
})

test('同批次按实例合并刷新，只补全当前组件的旧写法', () => {
  const app = definePlugin({
    ...plugin,
    act(_, name, cx) {
      cx.edit(unit, 'q', 'clear')
      cx.onlyRowsChanged(unit, 'items')
      if (name === 'full') {
        cx.redraw()
        cx.redraw(unit)
        cx.edit(plain, 'q', 'clear')
      }
    }
  }).createRuntime()
  app.turn([{ start: { id: 1n, protocol: 1, locale: 'en', settings: {}, data_dir: '', utc_offset_min: 0 } }])
  const batch = app.turn([
    ...[left, right, home].map(surface => ({ visible: { surface, visible: true } })),
    { act: { surface: left, act: { action: action('partial') } } },
    { act: { surface: right, act: { action: action('full') } } }
  ])
  assert.deepEqual(batch.filter(m => m.changed).map(m => m.changed), [{ surface: left, list: 'items' }, { surface: right }])
  assert.deepEqual(batch.filter(m => m.edit).map(m => m.edit.surface), [left, right, plain])
  app.dispose()
})

test('旧帧、缺省修订号和大编号在同一条线上往返，提交不抬高本地版本', () => {
  const app = definePlugin(plugin).createRuntime()
  const call = { act: { surface: left, act: { action: action('write'), value: 'F' } } }
  const result = parseWire(app.turnJson(stringifyWire([
    { start: { id: 1n, protocol: 1, locale: 'en', settings: {}, data_dir: '', utc_offset_min: 0 } },
    { render: { id: max, surface: left, frame: frame(left, 'C', max) } },
    call, call,
    { render: { id: 3n, surface: left, frame: { ...area, widget: { instance: left.instance, place: 'desktop', size: 'm' } } } },
    call,
    { render: { id: 4n, surface: left, frame: area } },
    call,
    { render: { id: 5n, surface: unit, frame: area } }
  ])))
  assert.equal(result[1].done.id, max)
  assert.deepEqual(result.filter(m => m['widget.update']).map(m => m['widget.update'].expected_revision), [max, max, 0])
  assert.equal(result.at(-1).done.body.button.label, 'legacy')
  app.dispose()
})

test('原样传递过期版本，拒绝跨卡写入、损失精度的版本和不完整的补丁', () => {
  const host = fake(definePlugin({
    ...plugin,
    act(_, name, cx) {
      const { instance, revision } = cx.env.frame.widget
      if (name === 'stale') cx.updateWidget(instance, revision - 1n, { unit: 'F' })
      if (name === 'other') cx.updateWidget(right.instance, revision, { unit: 'F' })
      if (name === 'rounded') cx.updateWidget(instance, Number(revision), { unit: 'F' })
      if (name === 'missing') cx.updateWidget(instance, revision, { unit: undefined })
    }
  })).start()
  host.render(left, frame(left, 'C', 9007199254740993n))
  for (const name of ['stale', 'other', 'rounded', 'missing']) host.act(left, { action: action(name) })
  assert.deepEqual(host.takeWidgetUpdates(), [
    { instance: left.instance, expected_revision: 9007199254740992n, patch: { unit: 'F' } }
  ])
  assert.deepEqual(host.problems.map(p => p.code), ['bad-params', 'bad-params', 'bad-params'])
  assert.deepEqual(host.texts(left), ['C'])
  assert.throws(() => host.render(left, frame(right, 'F', 3n)), { code: 'bad-params' })
  assert.deepEqual(host.texts(left), ['legacy'])
  host.stop()
})

test('旧的行刷新只排除当前实例，后发动作不继承这次点击的配置', () => {
  const seen = []
  const host = fake(definePlugin({
    ...plugin,
    act(_, name, cx) {
      if (name === 'rows') cx.rowsChanged(unit, 'items')
      if (name === 'post') cx.post('later')
      if (name === 'later') seen.push([cx.surface, cx.env.widgetInstance, read(cx.env)])
    }
  })).start()
  host.show(left)
  host.show(right)
  host.render(left, frame(left, 'C', 1n))
  host.act(left, { action: action('rows') })
  assert.deepEqual(host.takeChanged(), [{ surface: left, list: 'items' }, { surface: right }])
  host.act(left, { action: action('post') })
  assert.deepEqual(seen, [[undefined, undefined, 'legacy']])
  host.stop()
})

test('清单只声明一次，放置和收回按实例区分', () => {
  const a = surface(points.Banner, 'info', 'a')
  const b = surface(points.Banner, 'info', 'b')
  const host = fake(definePlugin({
    ...plugin,
    start(_, cx) {
      cx.put(a, { title: 'A' })
      cx.put(b, { title: 'B' })
    },
    act(_, _action, cx) { cx.remove(a) }
  })).manifest({ points: [{ kind: points.Banner, id: 'info' }] }).start()
  host.act(a, { action: action('remove') })
  assert.equal(host.banner('info', 'a'), undefined)
  assert.equal(host.banner('info', 'b').title, 'B')
  host.stop()
})
