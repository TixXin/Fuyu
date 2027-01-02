import { Buffer } from 'node:buffer'
import api from './generated/api.mjs'
import contracts from './generated/contracts.mjs'
import system from './generated/system.mjs'
import view from './generated/view.mjs'

const definitions = { ...api, ...view, ...system, ...contracts }
const limits = { u64: [0n, (1n << 64n) - 1n], i64: [-(1n << 63n), (1n << 63n) - 1n] }
export const messageLimit = 4 << 20
export const size = text => Buffer.byteLength(text, 'utf8')

export function error(code, message, permission) {
  return Object.assign(new Error(message), { code }, typeof permission === 'string' ? { permission } : {})
}

export function failure(reason, fallback = 'bad-result') {
  return {
    ...(typeof reason?.permission === 'string' && { permission: reason.permission }),
    code: typeof reason?.code === 'string' ? reason.code : fallback,
    message: String(reason?.message ?? reason).slice(0, 4096).toWellFormed()
  }
}

export function synced(result) {
  if (typeof result?.then === 'function') {
    Promise.resolve(result).catch(() => {})
    throw TypeError('Use cx.run for asynchronous work')
  }
  return result
}

function real(value) {
  if (!Number.isFinite(value)) throw TypeError('Expected a finite number')
  const text = Object.is(value, -0) ? '-0' : String(value)
  return JSON.rawJSON(/[.e]/i.test(text) ? text : text + '.0')
}

export function parseWire(text) {
  return JSON.parse(text, (_, value, context) => {
    if (typeof value !== 'number') return value
    if (/[.e]/i.test(context.source)) return real(value)
    return Number.isSafeInteger(value) ? value : BigInt(context.source)
  })
}

export function stringifyWire(batch) {
  const text = JSON.stringify(batch, function (_, value) {
    if (typeof value === 'bigint') return JSON.rawJSON(String(value))
    if (typeof value === 'number' && !Number.isFinite(value)) throw TypeError('Expected a finite number')
    if (typeof value === 'undefined') {
      if (Array.isArray(this)) throw TypeError('Not JSON')
      return undefined
    }
    if (typeof value === 'function' || typeof value === 'symbol') throw TypeError('Not JSON')
    return value
  })
  if (text === undefined) throw TypeError('Not JSON')
  return text
}

function record(value) {
  return value !== null && typeof value === 'object' && [Object.prototype, null].includes(Object.getPrototypeOf(value)) && !JSON.isRawJSON(value)
}

export function json(value, allowBig = true) {
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return value
  if (typeof value === 'number' && Number.isFinite(value) && (!Number.isInteger(value) || Number.isSafeInteger(value))) return value
  if (allowBig && typeof value === 'bigint' && value >= limits.i64[0] && value <= limits.u64[1]) return value
  if (JSON.isRawJSON(value)) return Number(value.rawJSON)
  if (Array.isArray(value)) return Array.from(value, x => json(x, allowBig))
  if (record(value) && !Object.getOwnPropertySymbols(value).length) {
    return Object.fromEntries(
      Object.entries(value)
        .filter(([, x]) => x !== undefined)
        .map(([key, x]) => [key, json(x, allowBig)])
    )
  }
  throw TypeError('Expected a JSON value without precision loss')
}

export function base64(value) {
  if (!(value instanceof Uint8Array)) throw TypeError('Expected Uint8Array')
  return Buffer.from(value).toString('base64')
}

export function bytes(text) {
  if (typeof text !== 'string') throw TypeError('Expected Base64')
  const data = Buffer.from(text, 'base64')
  if (data.toString('base64') !== text) throw TypeError('Invalid Base64')
  return new Uint8Array(data)
}

function sql(value, writing) {
  if (value === null || typeof value === 'string') return value
  if (writing) {
    if (typeof value === 'number') {
      if (!Number.isFinite(value)) throw TypeError('Expected a finite SQLite real')
      return { f: Object.is(value, -0) ? '-0e0' : value.toExponential().replace('e+', 'e') }
    }
    if (value instanceof Uint8Array) return { base64: base64(value) }
  } else {
    if (JSON.isRawJSON(value)) return Number(value.rawJSON)
    if (typeof value === 'number' && Number.isFinite(value) && !Number.isInteger(value)) return value
    if (typeof value === 'boolean') return value ? 1n : 0n
    if (record(value) && Object.keys(value).length === 1) {
      if (typeof value.f === 'string' && /^-?\d+(?:\.\d+)?(?:e[+-]?\d+)?$/i.test(value.f)) {
        const n = Number(value.f)
        if (Number.isFinite(n)) return n
        throw TypeError('Expected a finite SQLite real')
      }
      return bytes(value.base64)
    }
  }
  return convert('i64', value, writing)
}

function convert(type, value, writing, path = '$') {
  const bad = () => { throw TypeError(path + ': expected ' + (Array.isArray(type) ? type[0] : type)) }
  const nested = (spec, item, key) => convert(spec, item, writing, path + '.' + key)
  if (typeof type === 'string') {
    if (Object.hasOwn(definitions, type)) return convert(definitions[type], value, writing, path)
    switch (type) {
      case 'RawValue': return value
      case 'json': return json(value)
      case 'bytes': return writing ? base64(value) : bytes(value)
      case 'sql': return sql(value, writing)
      case 'String': return typeof value === 'string' ? value : bad()
      case 'bool': return typeof value === 'boolean' ? value : bad()
      case '()': return value === null || (writing && value === undefined) ? null : bad()
      case 'u64': case 'i64': {
        const n = !writing && Number.isSafeInteger(value) ? BigInt(value) : value
        const [min, max] = limits[type]
        return typeof n === 'bigint' && n >= min && n <= max ? n : bad()
      }
      case 'f32': case 'f64': {
        const n = JSON.isRawJSON(value) ? Number(value.rawJSON) : value
        return Number.isFinite(n) && (type !== 'f32' || Number.isFinite(Math.fround(n))) ? n : bad()
      }
      default: {
        if (!/^[iu](8|16|32)$/.test(type) || !Number.isInteger(value)) return bad()
        const span = 2 ** Number(type.slice(1))
        const min = type[0] === 'i' ? -span / 2 : 0
        return value >= min && value < min + span ? value : bad()
      }
    }
  }
  const [kind, inner, tag] = type
  switch (kind) {
    case 'option': return value === null ? null : convert(inner, value, writing, path)
    case 'union':
      for (const spec of inner) {
        try { return convert(spec, value, writing, path) }
        catch (e) { if (!(e instanceof TypeError)) throw e }
      }
      return bad()
    case 'array': case 'known': case 'tuple': {
      if (!Array.isArray(value) || (kind === 'tuple' && value.length !== type.length - 1)) return bad()
      const result = []
      for (const [i, x] of value.entries()) {
        try { result.push(nested(kind === 'tuple' ? type[i + 1] : inner, x, i)) }
        catch (e) { if (kind !== 'known' || writing) throw e }
      }
      return result
    }
    case 'map':
      if (!record(value)) return bad()
      return Object.fromEntries(
        Object.entries(value)
          .filter(([, x]) => x !== undefined)
          .map(([key, x]) => [key, nested(inner, x, key)])
      )
    case 'object': {
      if (!record(value)) return bad()
      const result = {}
      for (const [field, spec] of Object.entries(inner)) {
        if (field === '*') continue
        const key = field.replace(/\?$/, '')
        if (!Object.hasOwn(value, key) || value[key] === undefined) {
          if (field.endsWith('?')) continue
          throw TypeError(path + '.' + key + ' is required')
        }
        result[key] = nested(spec, value[key], key)
      }
      for (const key of Object.keys(value)) {
        if (Object.hasOwn(result, key) || Object.hasOwn(inner, key + '?')) continue
        if (inner['*']) {
          if (value[key] !== undefined) Object.defineProperty(result, key, { value: nested(inner['*'], value[key], key), enumerable: true })
        } else if (writing || tag === 'strict') throw TypeError(path + '.' + key + ' is unknown')
      }
      return result
    }
    case 'enum': {
      const fallback = !writing && type[3]
      if (!tag && typeof value === 'string') {
        if (fallback && !Object.hasOwn(inner, value)) return fallback
        return inner[value] === null ? value : bad()
      }
      if (!record(value) || (!tag && Object.keys(value).length !== 1)) return bad()
      const key = tag ? value[tag] : Object.keys(value)[0]
      if (fallback && type[4] === 'edit') {
        if (!Object.hasOwn(inner, key) || key === fallback) return fallback
        if (key === 'clear' && value[key] === null) return key
      }
      if (typeof key !== 'string' || !Object.hasOwn(inner, key)) return bad()
      const spec = inner[key]
      if (!tag) return spec ? { [key]: nested(spec, value[key], key) } : bad()
      const { [tag]: label, ...body } = value
      if (!spec && writing && Object.keys(body).length) return bad()
      return { [tag]: label, ...(spec ? nested(spec, body, key) : {}) }
    }
    default: return bad()
  }
}

export const encode = (spec, value) => convert(spec, value, true)
export const decode = (spec, value) => convert(spec, value, false)

export function frames(messages) {
  const batches = []
  let current = [], used = 2
  for (const item of messages) {
    const length = size(stringifyWire(item))
    if (used + length + Number(current.length > 0) > messageLimit) {
      batches.push(current)
      current = []
      used = 2
    }
    used += length + Number(current.length > 0)
    current.push(item)
  }
  batches.push(current)
  return batches
}
