import { readFileSync } from 'node:fs'
import { createRequire, isBuiltin } from 'node:module'
import { dirname, join, resolve } from 'node:path'

const { main, texts, names } = JSON.parse(readFileSync(0, 'utf8'))
const require = createRequire(join(process.cwd(), 'package.json'))
const pkg = require('./package.json')
const baseline = [26, 13, 1]
function supports(range) {
  function accepts(token) {
    if (token === '*' || token === 'x') return true
    const m = token.match(/^(>=|<=|>|<|~|\^|=)?v?(\d+)(?:\.(\d+|x|\*))?(?:\.(\d+|x|\*))?$/)
    if (!m) return false
    const [, op, ...fields] = m
    const parts = fields.map(Number)
    const index = baseline.findIndex((n, i) => !Number.isNaN(parts[i]) && n !== parts[i])
    const cmp = index === -1 ? 0 : baseline[index] - parts[index]
    switch (op) {
      case '>=': return cmp >= 0
      case '<=': return cmp <= 0
      case '>': return cmp > 0
      case '<': return cmp < 0
      case '^': return cmp >= 0 && parts[0] === baseline[0]
      case '~': return cmp >= 0 && parts[0] === baseline[0] && (Number.isNaN(parts[1]) || parts[1] === baseline[1])
      default: return cmp === 0
    }
  }
  return typeof range === 'string' && range.split('||').some(term => term.trim()
    .replace(/^(\S+)\s+-\s+(\S+)$/, '>=$1 <=$2').replace(/([<>=~^])\s+/g, '$1').split(/\s+/).every(accepts))
}
if (pkg.engines?.node !== undefined && !supports(pkg.engines.node)) {
  throw Error('请核对 engines.node / expected Node ' + baseline.join('.') + ' in ' + String(pkg.engines.node))
}

const ts = require('typescript')
let esbuild
try { esbuild = require('esbuild') }
catch { esbuild = createRequire(require.resolve('vite'))('esbuild') }
const dependency = pkg.devDependencies?.['@fuyu-app/plugin'] ?? pkg.dependencies?.['@fuyu-app/plugin']
const sdk = dependency?.startsWith('file:') ? resolve(dependency.slice(5)) : dirname(require.resolve('@fuyu-app/plugin'))
const entry = resolve(main)
const program = ts.createProgram([entry], {
  target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler,
  allowJs: true, noEmit: true, strict: true, allowImportingTsExtensions: true, resolveJsonModule: true,
  paths: { '@fuyu-app/plugin': [join(sdk, 'index.d.ts')] }
})
const diagnostics = ts.getPreEmitDiagnostics(program)
if (diagnostics.length) {
  throw Error(ts.formatDiagnostics(diagnostics, {
    getCanonicalFileName: x => x, getCurrentDirectory: process.cwd, getNewLine: () => '\n'
  }))
}
const checker = program.getTypeChecker()
const source = program.getSourceFile(entry)
const symbol = source && checker.getSymbolAtLocation(source)
const plugin = symbol && checker.getExportsOfModule(symbol).find(s => s.name === 'default')
if (!plugin || ['initial', 'view', 'act', 'createRuntime'].some(key => !checker.getTypeOfSymbolAtLocation(plugin, source).getProperty(key))) {
  throw Error('入口应默认导出 definePlugin(...) / expected export default definePlugin(...)')
}
const uses = new Set()
let dynamic = false
for (const file of program.getSourceFiles()) {
  if (file.isDeclarationFile || file.fileName.includes('/node_modules/')) continue
  const symbols = new Map()
  for (const statement of file.statements) {
    if (!ts.isImportDeclaration(statement) || statement.moduleSpecifier.text !== '@fuyu-app/plugin') continue
    for (const binding of statement.importClause?.namedBindings?.elements ?? []) {
      const name = (binding.propertyName ?? binding.name).text
      if (Object.hasOwn(names, name)) symbols.set(binding.name.text, names[name])
    }
  }
  function visit(node) {
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)) {
      const method = node.expression.name.text
      if (method === 'patchSettings') uses.add(names.OwnSettingsV1)
      if (method === 'watch' || method === 'service') {
        let arg = node.arguments[0]
        while (arg && ts.isPropertyAccessExpression(arg)) arg = arg.expression
        const name = arg && symbols.get(arg.text)
        if (name) uses.add(name)
        else dynamic = true
      }
    }
    ts.forEachChild(node, visit)
  }
  visit(file)
}
const contents = [
  'import plugin from ' + JSON.stringify(entry),
  'const definition = Object.assign(plugin, { texts: JSON.parse(' + JSON.stringify(JSON.stringify(texts)) + ') })',
  'export default definition',
  "export { parseWire, stringifyWire } from '@fuyu-app/plugin'",
  'export const createRuntime = options => definition.createRuntime(options)'
].join('\n')
const result = await esbuild.build({
  stdin: { contents, resolveDir: process.cwd(), sourcefile: 'fuyu-entry.mjs' },
  alias: { '@fuyu-app/plugin': join(sdk, 'index.mjs') },
  platform: 'node', format: 'esm', target: 'node22', bundle: true, write: false,
  metafile: true, outfile: 'plugin.mjs', logLevel: 'silent', legalComments: 'inline',
  logOverride: { 'unsupported-dynamic-import': 'error', 'unsupported-require-call': 'error' }
})
const [output] = result.outputFiles
if (result.outputFiles.length !== 1 || output.contents.length > 5 * 1024 * 1024) {
  throw Error('只允许一个入口，最多 5 MiB / expected one ESM file up to 5 MiB')
}
for (const { path, external } of result.metafile.outputs['plugin.mjs'].imports) {
  if (!external || !isBuiltin(path)) throw Error('未打包的模块 / unbundled module: ' + path)
}
function inspect(node) {
  if (ts.isCallExpression(node)) {
    const expr = node.expression
    if (expr.kind === ts.SyntaxKind.ImportKeyword || (ts.isIdentifier(expr) && /^(__)?require\d*$/.test(expr.text))) {
      const arg = node.arguments[0]
      if (!arg || !ts.isStringLiteral(arg) || !isBuiltin(arg.text)) {
        throw Error('无法静态打包 / unresolved module: ' + node.getText().slice(0, 150))
      }
    }
  }
  ts.forEachChild(node, inspect)
}
inspect(ts.createSourceFile('plugin.mjs', output.text, ts.ScriptTarget.Latest, true, ts.ScriptKind.JS))
const prelude = /\b__require\d*\s*\(/.test(output.text)
  ? 'import { createRequire as fuyuRequire } from "node:module"\nconst require = fuyuRequire(import.meta.url)\n'
  : ''
process.stdout.write(JSON.stringify({ code: prelude + output.text, uses: [...uses], dynamic }))
