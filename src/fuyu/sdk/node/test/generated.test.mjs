import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import test from 'node:test'
import { fileURLToPath } from 'node:url'
import { HttpServerV1, IslandV1, ProcessV1 } from '@fuyu/plugin'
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
  assert.deepEqual(decode('api.LiveValue', [1, 2]), [1, 2])
})
