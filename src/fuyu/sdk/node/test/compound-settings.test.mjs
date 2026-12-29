import assert from 'node:assert/strict'
import test from 'node:test'
import { definePlugin, page, readSettings, view } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'

const presetFields = [
  {
    key: 'presets',
    kind: 'list',
    id_key: 'id',
    default: [{ id: 'row-0', label: '默认', weight: 1 }],
    item_fields: [
      { key: 'id', kind: 'text' },
      { key: 'label', kind: 'text' },
      { key: 'enabled', kind: 'toggle', default: true },
      { key: 'weight', kind: 'number' },
      {
        key: 'mode',
        kind: 'choice',
        default: 'fast',
        options: ['fast', { value: 'slow', zh: '慢', en: 'Slow' }]
      }
    ]
  },
  {
    key: 'inputFiles',
    kind: 'file',
    multiple: true,
    default: []
  },
  {
    key: 'singleFile',
    kind: 'file',
    default: ''
  },
  {
    key: 'plainTags',
    kind: 'list',
    default: ['alpha']
  },
  {
    key: 'retryCount',
    kind: 'choice',
    default: 3
  }
]

const requiredFields = [
  {
    key: 'requiredRules',
    kind: 'list',
    id_key: 'id',
    unique_by: 'code',
    item_fields: [
      { key: 'id', kind: 'text' },
      { key: 'code', kind: 'text' },
      { key: 'days', kind: 'weekday', default: [1, 5] }
    ]
  },
  {
    key: 'watchFolders',
    kind: 'folder',
    multiple: true
  },
  {
    key: 'singleFolder',
    kind: 'folder'
  }
]

test('legacy scalar and plain list calls remain compatible', () => {
  const fields = [
    { key: 'months', kind: 'choice', default: 3 },
    { key: 'enabled', kind: 'toggle', default: true },
    { key: 'unit', kind: 'select', default: '24' },
    { key: 'tags', kind: 'list', default: ['one'] },
    { key: 'configPath', kind: 'file', multiple: false, default: '' }
  ]
  assert.deepEqual(
    readSettings({ settings: { months: ' 0 ', enabled: false, unit: 12, tags: ['a', 7], configPath: 'C:/a.toml' } }, fields),
    { months: 0, enabled: false, unit: '12', tags: ['a', '7'], configPath: 'C:/a.toml' }
  )
  assert.deepEqual(
    readSettings({ settings: {} }, fields),
    { months: 3, enabled: true, unit: '24', tags: ['one'], configPath: '' }
  )
})

test('missing keys fall back to effective defaults or throw not-found without defaults', () => {
  assert.deepEqual(readSettings({ settings: {} }, presetFields), {
    presets: [{ id: 'row-0', label: '默认', weight: 1, enabled: true, mode: 'fast' }],
    inputFiles: [],
    singleFile: '',
    plainTags: ['alpha'],
    retryCount: 3
  })

  for (const field of requiredFields) {
    assert.throws(
      () => readSettings({ settings: {} }, [field]),
      err => err?.code === 'not-found' && err.message.includes(field.key)
    )
  }

  assert.throws(
    () => readSettings({ settings: {} }, [{ ...requiredFields[1], default: null }]),
    err => err?.code === 'not-found' && err.message.includes('watchFolders')
  )
})

test('empty and non-empty compound values preserve JSON types, row order, duplicate labels, and unknown columns', () => {
  assert.deepEqual(
    readSettings({
      settings: {
        presets: [],
        inputFiles: [],
        singleFile: '',
        plainTags: [],
        retryCount: 0
      }
    }, presetFields),
    {
      presets: [],
      inputFiles: [],
      singleFile: '',
      plainTags: [],
      retryCount: 0
    }
  )

  const frozenRows = Object.freeze([
    Object.freeze({
      id: 'row-2',
      label: '同名标签',
      weight: 2.5,
      extraMeta: Object.freeze({ badge: 'v2', flags: Object.freeze([true, 1]) })
    }),
    Object.freeze({
      id: 'row-1',
      label: '同名标签',
      enabled: false,
      weight: 0,
      mode: 'slow'
    })
  ])
  const frozenFiles = Object.freeze(['C:\\Users\\甲\\笔记.txt', 'D:/素材/Cover Image.png'])
  const env = Object.freeze({
    settings: Object.freeze({
      presets: frozenRows,
      inputFiles: frozenFiles,
      singleFile: 'E:\\配置\\app.json',
      plainTags: Object.freeze(['中', 'en']),
      retryCount: ' 5 '
    })
  })

  const actual = readSettings(env, presetFields)
  assert.deepEqual(actual, {
    presets: [
      {
        id: 'row-2',
        label: '同名标签',
        enabled: true,
        weight: 2.5,
        mode: 'fast',
        extraMeta: { badge: 'v2', flags: [true, 1] }
      },
      {
        id: 'row-1',
        label: '同名标签',
        enabled: false,
        weight: 0,
        mode: 'slow'
      }
    ],
    inputFiles: ['C:\\Users\\甲\\笔记.txt', 'D:/素材/Cover Image.png'],
    singleFile: 'E:\\配置\\app.json',
    plainTags: ['中', 'en'],
    retryCount: 5
  })
  assert.equal(typeof actual.presets[0].enabled, 'boolean')
  assert.equal(typeof actual.presets[0].weight, 'number')

  actual.presets[0].label = '改写副本'
  actual.presets[0].extraMeta.flags.push(false)
  actual.presets.push({ id: 'row-3', label: '新增', enabled: true, weight: 3, mode: 'fast' })
  actual.inputFiles.push('F:/extra.txt')
  assert.equal(frozenRows.length, 2)
  assert.equal(frozenRows[0].label, '同名标签')
  assert.deepEqual(frozenRows[0].extraMeta.flags, [true, 1])
  assert.equal(frozenFiles.length, 2)
})

test('Windows drive paths, UNC paths, bilingual paths, and macOS .app bundles work in fake host rounds', () => {
  const app = definePlugin({
    initial: () => ({}),
    view(_, __, env) {
      const a = readSettings(env, presetFields)
      const b = readSettings(env, requiredFields)
      return view.column([
        view.text(a.inputFiles.join('|')),
        view.text(b.watchFolders.join('|')),
        view.text(a.singleFile + '|' + b.singleFolder),
        view.text(b.requiredRules.map(r => `${r.id}:${r.code}:${r.days.join(',')}`).join(';'))
      ])
    },
    act() {}
  })

  const host = fake(app)
    .system('windows')
    .setting('inputFiles', ['C:\\Program Files\\浮屿\\fuyu.exe', 'D:/文档/双语 Report.docx'])
    .setting('watchFolders', ['C:\\Users\\甲\\工作区', '//nas/共享/项目 Archive'])
    .setting('singleFile', 'C:\\Users\\甲\\配置.toml')
    .setting('singleFolder', 'E:\\备份\\2026')
    .setting('requiredRules', [{ id: 'row-1', code: 'WIN' }])
    .start()

  assert.deepEqual(host.texts(page()), [
    'C:\\Program Files\\浮屿\\fuyu.exe|D:/文档/双语 Report.docx',
    'C:\\Users\\甲\\工作区|//nas/共享/项目 Archive',
    'C:\\Users\\甲\\配置.toml|E:\\备份\\2026',
    'row-1:WIN:1,5'
  ])

  host.changeSettings({
    inputFiles: ['/Applications/Visual Studio Code.app', '/Users/甲/文稿/清单 Summary.pdf'],
    watchFolders: ['/Users/甲/Projects/浮屿', '/Applications/Utilities/Terminal.app'],
    singleFile: '/Applications/Safari.app',
    singleFolder: '/Volumes/SSD/素材 Assets',
    requiredRules: [
      { id: 'row-9', code: 'MAC-A', days: [2, 4, 6] },
      { id: 'row-3', code: 'MAC-B' }
    ]
  })

  assert.deepEqual(host.texts(page()), [
    '/Applications/Visual Studio Code.app|/Users/甲/文稿/清单 Summary.pdf',
    '/Users/甲/Projects/浮屿|/Applications/Utilities/Terminal.app',
    '/Applications/Safari.app|/Volumes/SSD/素材 Assets',
    'row-9:MAC-A:2,4,6;row-3:MAC-B:1,5'
  ])
})

test('invalid records, duplicate ids, mixed single/multi paths, and bad declarations throw without fallback', () => {
  const badPresets = [
    null,
    'not-array',
    {},
    ['row-1'],
    [null],
    [123],
    [[]],
    [{ label: '缺行号', weight: 1 }],
    [{ id: '   ', label: '空白行号', weight: 1 }],
    [{ id: 1, label: '数字行号', weight: 1 }],
    [
      { id: 'dup', label: '第一行', weight: 1 },
      { id: 'dup', label: '第二行', weight: 2 }
    ],
    [{ id: 'row-1', label: '缺必填列' }],
    [{ id: 'row-1', label: '错布尔', enabled: 'true', weight: 1 }],
    [{ id: 'row-1', label: '错数值', weight: '1' }],
    [{ id: 'row-1', label: '空覆盖默认', enabled: null, weight: 1 }],
    [{ id: 'row-1', label: '未定义覆盖默认', enabled: undefined, weight: 1 }],
    [{ id: 'row-1', label: '错选项', weight: 1, mode: 'turbo' }],
    [, { id: 'row-1', label: '稀疏数组', weight: 1 }],
    [JSON.rawJSON('1.5')]
  ]
  for (const presets of badPresets) {
    assert.throws(
      () => readSettings({ settings: { presets } }, [presetFields[0]]),
      err => err?.code === 'bad-params' && err.message.includes('presets')
    )
  }

  assert.throws(
    () => readSettings({
      settings: {
        requiredRules: [
          { id: 'r1', code: 'DUP' },
          { id: 'r2', code: 'DUP' }
        ]
      }
    }, [requiredFields[0]]),
    err => err?.code === 'bad-params' && err.message.includes('requiredRules')
  )

  for (const badMultiPath of ['C:/single.txt', '', [''], ['C:/ok.txt', ''], ['C:/bad\0path.txt'], [123], [null], [, 'C:/hole.txt']]) {
    assert.throws(
      () => readSettings({ settings: { inputFiles: badMultiPath } }, [presetFields[1]]),
      err => err?.code === 'bad-params' && err.message.includes('inputFiles')
    )
  }

  for (const badSinglePath of [[], ['C:/multi.txt'], null, true, {}]) {
    assert.throws(
      () => readSettings({ settings: { singleFile: badSinglePath } }, [presetFields[2]]),
      err => err?.code === 'bad-params' && err.message.includes('singleFile')
    )
  }

  const badDeclarations = [
    [{ key: 'badMultiOnText', kind: 'text', multiple: true }, 'bad-params'],
    [{ key: 'badMultiSave', kind: 'file', multiple: true, mode: 'save' }, 'bad-params'],
    [{ key: 'badMultiType', kind: 'folder', multiple: 'yes' }, 'bad-params'],
    [{ key: 'emptyCols', kind: 'list', id_key: 'id', item_fields: [] }, 'bad-params'],
    [{ key: 'missingIdKey', kind: 'list', item_fields: [{ key: 'id', kind: 'text' }] }, 'bad-params'],
    [{ key: 'numericIdKey', kind: 'list', id_key: 'id', item_fields: [{ key: 'id', kind: 'number' }] }, 'bad-params'],
    [{
      key: 'nestedFile',
      kind: 'list',
      id_key: 'id',
      item_fields: [{ key: 'id', kind: 'text' }, { key: 'f', kind: 'file' }]
    }, 'bad-params'],
    [{
      key: 'futureCol',
      kind: 'list',
      id_key: 'id',
      item_fields: [{ key: 'id', kind: 'text' }, { key: 'x', kind: 'quantum' }]
    }, 'unsupported'],
    [{ key: 'futureMulti', kind: 'quantum', multiple: true }, 'unsupported']
  ]
  for (const [decl, code] of badDeclarations) {
    assert.throws(
      () => readSettings({ settings: { [decl.key]: [] } }, [decl]),
      err => err?.code === code && err.message.includes(decl.key)
    )
  }
})
