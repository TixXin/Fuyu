import { readFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import { protocol } from '../../node/index.mjs'

const sdk = new URL('../../node/index.mjs', import.meta.url)
registerHooks({
  resolve(name, context, next) {
    return name === '@fuyu-app/plugin' ? { shortCircuit: true, url: sdk.href } : next(name, context)
  }
})

const { default: label } = await import('./node/src/index.ts')
const read = file => readFileSync(new URL(file, import.meta.url), 'utf8')
const { fuyu } = JSON.parse(read('./node/package.json'))
const [field] = fuyu.settings
const [point] = fuyu.points
const surface = { point: point.kind, id: point.id }
const views = []
for (const locale of ['zh', 'en']) {
  const labels = Object.fromEntries(read('./node/text/' + locale + '.toml').trim().split(/\r?\n/).map(line => {
    const [key, value] = line.split(' = ')
    return [key, JSON.parse(value)]
  }))
  const ui = label.createRuntime({ texts: { [locale]: labels } })
  const settings = { [field.key]: field.default }
  const frame = { width: 320, height: fuyu.settings_blocks[0].height, dark: false }
  let id = 1n
  ui.turn([{ start: { protocol, id, locale, settings, data_dir: '', system: 'windows', utc_offset_min: 0 } }])
  const visible = value => ui.turn([{ visible: { surface, visible: value } }])
  const panels = []
  function paint(target) {
    const messages = ui.turn([{ render: { surface: target, id: ++id, frame } }])
    const tree = messages.find(item => item.done?.id === id)?.done.body
    if (!tree) throw Error(messages.find(item => item.failed)?.failed.failure.message ?? '无法画预览')
    const [{ form }, { button }] = tree.stack.children
    const row = form.sections[0].rows[0]
    panels.push({ name: row.title, ...row.control.status, button: button.label })
    return button.on
  }
  visible(true)
  const action = paint(surface)
  const reply = ui.turn([{ act: { surface, act: { action } } }])
  for (const { changed } of reply) if (changed) paint(changed.surface)
  visible(false)
  visible(true)
  paint(surface)
  visible(false)
  ui.turn([{ stop: { id: ++id } }])
  views.push({ locale, group: fuyu.settings_groups[0].title[locale], field: field.title[locale],
    caption: field.default, title: point.title[locale], panels, ...frame })
}
process.stdout.write(JSON.stringify(views))
