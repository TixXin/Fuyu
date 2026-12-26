import { error, size } from './codec.mjs'

export const TRANSFER_MAX_BYTES = 256 << 10
export const TRANSFER_MAX_RECORDS = 1024
const format = 1
const maxFields = 32

function invalid() {
  throw error('bad-params', 'Invalid transfer')
}

function unsupported() {
  throw error('unsupported', 'Unsupported transfer format, service or data version')
}

function tooLarge() {
  throw error('too-large', 'Transfer exceeds size or record limit')
}

function fields(value, count) {
  if (value === null || typeof value !== 'object' || ![Object.prototype, null].includes(Object.getPrototypeOf(value))) invalid()
  const keys = Reflect.ownKeys(value)
  if (keys.length > maxFields || (count !== undefined && keys.length !== count)) invalid()
  for (const key of keys) {
    const field = Object.getOwnPropertyDescriptor(value, key)
    if (typeof key !== 'string' || !field.enumerable || !Object.hasOwn(field, 'value')) invalid()
  }
  return keys
}

function exact(value, names) {
  fields(value, names.length)
  if (names.some(name => !Object.hasOwn(value, name))) invalid()
}

function name(part) {
  return /^[a-z0-9][a-z0-9_.-]{0,63}$/.test(part) && !part.endsWith('.')
}

function checkSource(source) {
  if (typeof source !== 'string' || !source.startsWith('@')) invalid()
  const parts = source.slice(1).split('/')
  if (parts.length !== 2 || !parts.every(name)) invalid()
}

function version(n) {
  return Number.isInteger(n) && n > 0 && n <= 0xffffffff
}

function checkSchema(schema) {
  exact(schema, ['service', 'dataVersion', 'fields'])
  const { service, dataVersion, fields: types } = schema
  if (typeof service !== 'string' || !version(dataVersion)) invalid()
  const parts = service.split('/v')
  if (parts.length !== 2 || !name(parts[0]) || !/^[1-9][0-9]{0,8}$/.test(parts[1])) invalid()
  const keys = fields(types)
  if (!keys.length) invalid()
  for (const key of keys) {
    if (!/^[A-Za-z][A-Za-z0-9_]{0,63}$/.test(key) || !['text', 'boolean', 'integer'].includes(types[key])) invalid()
  }
  return keys
}

function text(value, limit) {
  return typeof value === 'string' && size(value) <= limit && value.isWellFormed()
    && /\P{White_Space}/u.test(value) && !value.includes('\0')
}

function checked(records, schema, keys) {
  if (!Array.isArray(records)) invalid()
  if (records.length > TRANSFER_MAX_RECORDS) tooLarge()
  const result = new Map()
  let bytes = 0
  for (const record of records) {
    exact(record, ['key', 'body'])
    const { key, body } = record
    if (!text(key, 256) || /\p{Cc}/u.test(key) || result.has(key)) invalid()
    exact(body, keys)
    bytes += size(key)
    const copy = {}
    for (const field of keys) {
      const value = body[field]
      bytes += field.length
      switch (schema.fields[field]) {
        case 'text':
          if (!text(value, 4096)) invalid()
          bytes += size(value)
          break
        case 'boolean':
          if (typeof value !== 'boolean') invalid()
          break
        case 'integer':
          if (!Number.isSafeInteger(value) || Object.is(value, -0)) invalid()
          break
        default: invalid()
      }
      copy[field] = value
    }
    if (bytes > TRANSFER_MAX_BYTES) tooLarge()
    result.set(key, copy)
  }
  return result
}

function rows(index) {
  return Array.from(index, ([key, body]) => ({ key, body }))
}

export function encodeTransfer(schema, source, records) {
  const keys = checkSchema(schema)
  checkSource(source)
  const { service, dataVersion } = schema
  const file = { format, service, dataVersion, source, records: rows(checked(records, schema, keys)) }
  const bytes = new TextEncoder().encode(JSON.stringify(file))
  if (bytes.length > TRANSFER_MAX_BYTES) tooLarge()
  return bytes
}

function checkTokens(json) {
  const levels = []
  const tokens = /("(?:\\.|[^"\\])*")([ \t\r\n]*:)?|[{}\[\]]|-?[0-9][0-9.eE+-]*/g
  for (const [token, string, colon] of json.matchAll(tokens)) {
    if (colon) {
      const names = levels.at(-1)
      const key = JSON.parse(string)
      if (names.size >= maxFields || names.has(key)) invalid()
      names.add(key)
    } else if (string) {
      continue
    } else if (token === '{' || token === '[') {
      if (levels.length >= 4) invalid()
      levels.push(new Set())
    } else if (token === '}' || token === ']') {
      levels.pop()
    } else if (token === '-0' || /[.eE]/.test(token) || !Number.isSafeInteger(Number(token))) {
      invalid()
    }
  }
}

function read(bytes, supported) {
  if (!(bytes instanceof Uint8Array) || !Array.isArray(supported)) invalid()
  if (bytes.byteLength > TRANSFER_MAX_BYTES) tooLarge()
  let json, file
  try {
    json = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes)
    file = JSON.parse(json)
  } catch {
    invalid()
  }
  checkTokens(json)
  exact(file, ['format', 'service', 'dataVersion', 'source', 'records'])
  if (!version(file.format) || !version(file.dataVersion) || typeof file.service !== 'string') invalid()
  if (file.format !== format) unsupported()
  checkSource(file.source)
  const matches = supported.filter(s => s?.service === file.service && s.dataVersion === file.dataVersion)
  if (!matches.length) unsupported()
  if (matches.length !== 1) invalid()
  const [schema] = matches
  const keys = checkSchema(schema)
  const index = checked(file.records, schema, keys)
  return { file, schema, keys, index }
}

export function decodeTransfer(bytes, supported) {
  return read(bytes, supported).file
}

export function previewTransfer(bytes, supported, current) {
  const { file, schema, keys, index } = read(bytes, supported)
  const existing = checked(current, schema, keys)
  const additions = [], conflicts = []
  let unchanged = 0
  for (const [key, body] of index) {
    const local = existing.get(key)
    if (!local) additions.push({ key, body })
    else if (keys.every(field => local[field] === body[field])) unchanged++
    else conflicts.push(key)
  }
  const { source, service, dataVersion } = file
  return {
    service, dataVersion, source, newCount: additions.length, unchanged, conflicts,
    additions: conflicts.length ? [] : additions
  }
}
