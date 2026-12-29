import { readFileSync } from 'node:fs'
import { registerHooks } from 'node:module'

const sdk = new URL('../../node/index.mjs', import.meta.url)
registerHooks({
  resolve(specifier, context, next) {
    return specifier === '@fuyu-app/plugin' ? { shortCircuit: true, url: sdk.href } : next(specifier, context)
  }
})

const { default: counter } = await import('./node/src/index.ts')
const read = file => readFileSync(new URL(file, import.meta.url), 'utf8')
const rail = JSON.parse(read('./node/package.json')).fuyu.points[0].edge
const dock = read('./rust/Cargo.toml')
const dimension = key => Number(dock.match(new RegExp(key + ' = ([0-9]+)'))[1])
const views = []
for (const locale of ['zh', 'en']) {
  const labels = Object.fromEntries(read('./node/text/' + locale + '.toml').trim().split(/\r?\n/).map(line => {
    const [key, value] = line.split(' = ')
    return [key, JSON.parse(value)]
  }))
  const surface = { point: 'plugin-window/v1', id: 'bar' }
  const frame = (side, width, height, count) => {
    const env = { frame: { width, height }, text: key => labels[key] }
    const { stack } = counter.view({ count }, surface, env)
    views.push({ name: 'edge-preview-' + side + '-' + locale, width, height, stack })
  }
  frame('bottom', dimension('length'), dimension('thickness'), 12)
  frame('right', rail.thickness, 720, 0)
}
process.stdout.write(JSON.stringify(views))
