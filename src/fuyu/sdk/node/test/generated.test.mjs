import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import test from 'node:test'
import { fileURLToPath } from 'node:url'
import { HttpServerV1, IslandV1, ProcessV1, ScreenRecordV1, SocketsV1 } from '@fuyu-app/plugin'
import { decode, encode } from '../codec.mjs'

test('开发包的类型和消息表与现有 Rust 契约重新生成的结果一致', () => {
  execFileSync(process.execPath, [fileURLToPath(new URL('../scripts/generate.mjs', import.meta.url)), '--check'])
  assert.equal(ProcessV1.methods.run.split, 'output_parts')
  assert.equal(HttpServerV1.methods.pending.split, 'pending_parts')
  assert.equal(IslandV1.name, 'island/v1')
  assert.equal(decode('api.Closed', 'future-reason'), 'unknown')
  assert.equal(decode('system.sound.audio.OutputKind', 'future-kind'), 'other')
  assert.equal(decode('api.Point', 'future/v1'), 'unknown')
  assert.equal(decode('api.Edit', { future: 42 }), 'unknown')
  assert.equal(decode('api.Edit', { clear: null }), 'clear')
  assert.deepEqual(encode('api.Edit', { set: '文字' }), { set: '文字' })
  assert.throws(() => decode('api.Edit', { set: 42 }))
  assert.throws(() => encode('api.Edit', { future: 42 }))
  assert.throws(() => encode('contracts.island.windows.OpenInstance', {}))
  assert.throws(() => encode('contracts.island.windows.UpdateWindow', {}))
  assert.deepEqual(encode('contracts.island.windows.OpenInstance', { window: 'board' }), { window: 'board' })
  assert.deepEqual(encode('contracts.island.windows.UpdateWindow', { id: 'board', title: 'Board' }), { id: 'board', title: 'Board' })
  assert.deepEqual(decode('api.LiveValue', [1, 2]), [1, 2])
})

test('常驻进程的标准输入、字节块和监听端口按契约编解码', () => {
  assert.equal(ProcessV1.methods.write_stdin.input, 'system.machine.process.WriteStdin')
  assert.equal(ProcessV1.methods.close_stdin.input, 'system.machine.process.KeptId')
  assert.equal(SocketsV1.methods.listening_of.input, 'u32')
  assert.deepEqual(
    encode('system.machine.process.WriteStdin', { id: 'ssh', run: 3n, data: new Uint8Array([0, 255]) }),
    { id: 'ssh', run: 3n, data: 'AP8=' }
  )
  assert.deepEqual(
    decode('system.machine.process.Said', { seq: 1n, line: '', bytes: 'AP8=', error: false, ended: null }),
    { seq: 1n, line: '', bytes: new Uint8Array([0, 255]), error: false, ended: null }
  )
})

test('ScreenRecordV1 按契约编解码开始、暂停、停止、进度与自动收尾消息', () => {
  assert.equal(ScreenRecordV1.name, 'screen-record/v1')
  assert.deepEqual(
    encode(ScreenRecordV1.methods.start.input, {
      target: { region: { x: 0, y: 0, width: 1280, height: 720 } },
      fps: 30,
      systemAudio: true
    }),
    {
      target: { region: { x: 0, y: 0, width: 1280, height: 720 } },
      fps: 30,
      systemAudio: true
    }
  )
  assert.deepEqual(
    encode(ScreenRecordV1.methods.start.input, { target: { window: '42' } }),
    { target: { window: '42' } }
  )
  assert.deepEqual(
    encode(ScreenRecordV1.methods.pause.input, { id: 7n, paused: true }),
    { id: 7n, paused: true }
  )
  assert.deepEqual(encode(ScreenRecordV1.methods.stop.input, { id: 7n }), { id: 7n })
  assert.deepEqual(encode(ScreenRecordV1.methods.cancel.input, { id: 7n }), { id: 7n })
  assert.deepEqual(
    decode(ScreenRecordV1.states.progress.output, { id: 7n, elapsedMs: 3200n, paused: false }),
    { id: 7n, elapsedMs: 3200n, paused: false }
  )
  assert.equal(decode(ScreenRecordV1.states.progress.output, null), null)
  assert.equal(
    decode(ScreenRecordV1.events.ended.output, { id: 7n, reason: 'future-reason' }).reason,
    'unknown'
  )
})
