import assert from 'node:assert/strict'
import test from 'node:test'
import { LanV1, LinksV1, definePlugin, view } from '@fuyu-app/plugin'
import { Fake } from '@fuyu-app/plugin/fake'

function plugin(extra) {
  return definePlugin({
    initial: () => ({ last: '' }),
    view: state => view.text(state.last),
    act(state, act) { state.last = act },
    ...extra
  })
}

test('WebSocket links carry headers, proxy choices and binary frames, and LAN discovery filters by service', async () => {
  const events = []
  const host = new Fake(plugin({
    start(_, cx) {
      const links = cx.service(LinksV1)
      cx.onDispose(cx.watch(LinksV1.events.happened, null, ev => { events.push(ev) }))
      cx.onDispose(cx.watch(LanV1.events.discovered, { service: '_hap._tcp' }, found => { events.push(found) }))
      cx.run(links.dial({
        name: 'ha',
        url: 'ws://192.168.1.10:8123/api/websocket',
        headers: [['Authorization', 'Bearer secret']],
        protocols: ['ha.v1'],
        proxy: { type: 'direct' }
      }), () => undefined)
      cx.run(links.send({ link: 3n, binary: new Uint8Array([1, 2]) }), () => undefined)
    }
  })).start()
  await host.settle()
  assert.deepEqual(host.calls().map(c => ({ service: c.service, method: c.method, body: c.body })), [
    {
      service: 'links/v1',
      method: 'dial',
      body: {
        name: 'ha',
        url: 'ws://192.168.1.10:8123/api/websocket',
        headers: [['Authorization', 'Bearer secret']],
        protocols: ['ha.v1'],
        proxy: { type: 'direct' }
      }
    },
    { service: 'links/v1', method: 'send', body: { link: 3n, binary: 'AQI=' } }
  ])
  assert.equal(host.emit(LinksV1.events.happened, { kind: 'binary', link: 3n, data: new Uint8Array([9, 8]) }), 1)
  const sample = { name: 'Lamp', host: 'lamp.local', addresses: ['192.168.1.20'], port: 80, txt: ['id=1'], gone: false }
  assert.equal(host.emit(LanV1.events.discovered, sample, { service: '_http._tcp' }), 0)
  assert.equal(host.emit(LanV1.events.discovered, sample, { service: '_hap._tcp' }), 1)
  assert.deepEqual(events, [{ kind: 'binary', link: 3n, data: new Uint8Array([9, 8]) }, sample])
})
