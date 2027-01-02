# 开发 Node 插件 / Writing a Node plugin

## 1. 声明入口 / Declare the entry

运行 `fuyu plugin new counter --runtime node --author me --sdk <sdk目录>`。目录可以指向 `sdk` 或 `sdk/node`。不传 `--sdk` 时模板按版本号从 npm 取开发包；要改开发包本身时才传本地路径。在新目录执行 `npm install --ignore-scripts`，保留锁文件。

Run `fuyu plugin new counter --runtime node --author me --sdk <sdk-directory>`. The path can point to `sdk` or `sdk/node`. Without it, the template takes that version of the SDK from npm; pass a local path only when you are changing the SDK itself. Run `npm install --ignore-scripts` in the project and keep the lockfile.

| 项目 / Field | 约定 / Rule |
|---|---|
| `name` | 用 `@作者/名字`。如有 `fuyu.id`，它必须相同。 / Use `@author/name`. An explicit `fuyu.id` must match. |
| `type`、`main` | `type` 写 `module`。`main` 默认是 `src/index.ts`，也支持包内的 `.mts`、`.js`、`.mjs`。 / Set `type` to `module`. The default `main` is `src/index.ts`. Local `.mts`, `.js` and `.mjs` entries also work. |
| `version`、`license`、`repository` | 前两项必填。发布前写源码地址。 / Version and license are required. Add the source URL before publishing. |
| `fuyu.runtime` | 明写 `"node"`。 / Set `"node"` explicitly. |
| `fuyu.title`、`fuyu.summary` | 各写 `zh` 和 `en`。 / Supply `zh` and `en` for both. |
| `fuyu.icon`、`fuyu.categories` | 图标放 `assets/`，用没有底色的单色线条：岛上只取形状、按文字颜色画，带底色块的会变成实心方块。至少写一个分类。 / Put the icon under `assets/`. Draw it as plain single-colour lines: the island keeps only its shape, so a filled background becomes a solid square. Provide at least one category. |
| `fuyu.points` | 例如 `{"kind":"island.page/v2","id":"main","title":{"zh":"计数","en":"Count"}}`。 / Register each surface with its kind, id and title. |
| `fuyu.commands`、`fuyu.settings` | 用 Rust 清单的键名，例如 `opens_files`、`show_if`。 / Keep the Rust manifest spelling. |
| `fuyu.settings_groups`、`fuyu.settings_blocks` | 和 `fuyu.points` 一起声明[自画设置块](#自画设置块)。 / Use with `fuyu.points` for custom settings blocks. |
| `fuyu.provides`、`fuyu.uses` | 写完整服务名。打包时自动补进认得出的调用，动态调用请手填；主程序拒绝清单外的调用。 / Use versioned service names. The build adds the calls it can see; list dynamic ones yourself. Undeclared calls are refused. |
| `fuyu.systems`、`fuyu.memory_mb` | 系统可填 `windows`、`macos`，省略表示两端。Worker 老生代堆上限默认 64 MiB，可填 1–512，进程总内存另计。 / Omit platforms for both systems. The worker old-generation heap limit defaults to 64 MiB (1–512). Total process memory can be higher. |

## 2. 写状态和界面 / State and views

```ts
import { definePlugin, view } from '@fuyu-app/plugin'

export default definePlugin<{ count: number }, 'add'>({
  initial: () => ({ count: 0 }),
  view(state, surface, env) {
    return view.button(env.text('count').replace('{n}', String(state.count)), 'add')
  },
  act(state, event) {
    if (event === 'add') state.count++
  }
})
```

`text/zh.toml` 写 `count = "已点 {n} 次"`，`text/en.toml` 写 `count = "Clicks: {n}"`。两份键要相同，可以用一层分节。`initial` 只在没有存档时调用。状态和 `cx.remember` 各限 1 MiB。只放能往返 JSON 的值。需要保存大整数时，自己转成十进制字符串。保存失败会通知 `stateSaved`。`cx.memory` 只在内存里保留，传 `null` 清掉。

Put `count = "已点 {n} 次"` in `text/zh.toml` and `count = "Clicks: {n}"` in `text/en.toml`. Both tables need matching keys and support one section level. `initial` runs only without a saved state. State and `cx.remember` each have a 1 MiB limit. Use JSON values and store large integers as decimal strings. `stateSaved` receives save failures. Clear volatile memory with `cx.remember(null)`.

`view` 只读状态。`view.button(label, act)` 自动编码动作。给其他节点的 `on` 传 `view.action(act)`。`view.row` 和 `view.column` 接收子节点数组。开发包有哪些构造方法，看 `@fuyu-app/plugin` 导出的 `nodes`，例如 `view.timeText({ clock: { ago: 1000n } })`。每棵树最多 500 个节点、12 层、256 KiB。

显示几点几分用 `view.timeText({ clock: { at: { at: 毫秒时刻 } } })`：主程序按系统的 12 / 24 小时制和时区画，系统里改了约 10 秒内跟着变。自己拼的字符串不会跟着变，插件也读不到系统的时制。

`rows(state, surface, list, from, to, env)` 返回所需范围内的行，左闭右开。一次最多 60 行。只改行时调用 `cx.onlyRowsChanged(surface, list)`。

Treat state as read-only in `view`. The button shortcut encodes actions. Use `view.action(act)` for an `on` prop. Rows and columns take child arrays. Check the exported `nodes` for SDK builders. A tree may have up to 500 nodes, 12 levels and 256 KiB. Return at most 60 rows for the half-open interval in `rows`. Use `cx.onlyRowsChanged(surface, list)` for a list-only refresh.

### 画界面的四种办法 / Four ways to draw

插件界面按谁来画分四种，拿不准就用组件：

| 办法 | 给什么 | 谁来画 | 能放哪 | 开着多占内存 | 怎么写 |
|---|---|---|---|---|---|
| 填内容 | 文字、图标、按钮、设置项 | 浮屿 | 收起条、浮条、悬停卡、横幅、侧边翼、菜单、设置页 | 几乎没有 | `cx.trail` / `cx.banner` / `cx.hover` / `cx.line` / `cx.wingAction`、清单 `commands` / `settings` |
| 组件 | 一棵组件树（含自定义配色、动效和画布） | 浮屿 | 岛页、页头按钮（`island.header/v2`）、收起条正中、首页和桌面组件、托盘卡、引导步骤、所有窗口、自画设置块 | 几乎没有 | `view` + `@fuyu-app/plugin` 的 `view.*` |
| 原生页面（试用） | TSX 页面（`nsh` / `nsh/base`） | 单独小程序，系统控件 | 只有普通窗口 | Mac 约 27 MB，Windows 约 69 MB | 清单 `native_page`（见[用原生页面画窗口](#用原生页面画窗口)） |
| 网页窗口 | HTML、CSS、JS | 系统网页控件 | 只有普通窗口 | Mac 约 52 MB，Windows 约 165 MB | 清单 `page`（见[用自己的网页画窗口](#用自己的网页画窗口)） |

原生页面目前在试用：仅官方插件和开发者模式（`fuyu plugin dev`）可用，且仅支持 Windows x64 和 Apple 芯片 Mac，其余情况退回画 `view`。网页和原生页面都支持加 `"page_by_choice": true` 与 `view` 并存。

There are four ways to draw UI: filled slots (`cx.trail`, `cx.banner`, `cx.hover`, `cx.line`, `cx.wingAction`, `commands`, `settings`), declarative components (`view.*`, including `island.header/v2` header buttons), native pages (`native_page`, on trial for official plugins and developer mode on Windows x64 and Apple Silicon macOS), and web page windows (`page`). When unsure, start with components.

当前开发包有下面三个构造方法，都要填非空白的 `name`。`nodes` 只列开发包认识的节点。Node 的 `env` 没有查询主程序节点支持情况的方法。兼容性不明时用文字兜底。必须用这些节点时，在 `fuyu.min_fuyu` 和市场版本里注明已核实的最低主程序版本。

The SDK exports all three builders below. Each requires a nonblank `name`. The `nodes` list describes the SDK. Node’s `env` has no host capability check for these nodes. Use text when support is uncertain. If a node is essential, specify the verified minimum host version in `fuyu.min_fuyu` and the marketplace release.

| 构造方法 / Builder | 使用条件 / Requirements |
|---|---|
| `view.chat` | 给非空且唯一的 `id`，最多 200 轮。不能放在列表行、表格单元格或预览内容里。 / Use a unique, nonblank `id` and up to 200 turns. Keep it outside list rows, table cells and previews. |
| `view.sprite` | `atlas` 用本地图片，填 `cell` 和非空的 `action`。`frames` 给 1 到 256 帧，每帧至少 20 毫秒。 / Supply a local atlas, cell size, nonblank action and 1–256 frames of at least 20 ms each. |
| `view.canvas` | `width` 和 `height` 各为 1 到 4096，`ops` 最多 512 条，`clip` 要配对 `restore`。 / Use dimensions of 1–4096 and at most 512 operations. Balance clips with restores. |

文字、图标、角标、数字、进度和图表的每组数据都能填 `color: view.color('#b3261e', '#ff6b6b')`，第二个是深色外观用的，可省。和底色太近时浮屿会调深浅。老主程序忽略它，按 `tone` 画。`env.supports('color')` 查主程序认不认识。

Set `color: view.color('#b3261e', '#ff6b6b')` on text, icons, badges, metrics, progress and chart series. The second value is for the dark look and may be left out. Fuyu adjusts lightness when the color is too close to the background. Older hosts ignore it and use `tone`. Check with `env.supports('color')`.

`view.column` 和 `view.row` 还能填三样：

```ts
view.column(cards, {
  colors: { base: view.color('#fff7ed', '#2b1a10'), accent: view.color('#c2410c') },
  backdrop: { color: view.color('#1e1b4b'), to: view.color('#7c3aed'), radius: 'medium' },
  motion: { enter: { opacity: 0, y: 12 }, stagger: 40, millis: 240 }
})
```

`backdrop` 铺自己的底，`colors` 换里面的整套配色，字的深浅由浮屿调。有自己的配色就在清单的 `fuyu` 里写 `"own_look": true`，用户能在设置里关掉。`motion` 写从哪进场，离场写 `leave` 并填 `key`，一直明暗交替写 `pulse: { lowest: 0.4, millis: 1600 }`。上限和在哪里不生效见[Rust 指南的同名几节](../GUIDE.md#整块的底和整页配色)，两边一样。

`backdrop` paints a block's own ground and `colors` recolors everything inside; Fuyu keeps the text readable. Set `"own_look": true` under `fuyu` in the manifest so people can switch it off in settings. `motion.enter` is where a block comes from. `leave` needs a `key`. `pulse` breathes. Motion is at most 600 ms, delay plus stagger at most 400 ms, and it ends at once with reduced motion.

按清单读设置时，从 `@fuyu-app/plugin` 导入 `readSettings`。把清单里的设置数组以 `as const` 声明，传给 `readSettings(cx.env, fields)`。TypeScript 会推断各键的类型。只在缺键时用默认值。没有默认值报 `not-found`。数字和数字字符串可以互读，其他类型错误报 `bad-params`。

按钮和 `view.action` 只收可保存的 JSON 值。服务返回的 `bigint` 编号要先转十进制字符串，例如 `view.button('打开', { id: String(id) })`。处理动作时用 `BigInt(event.id)` 还原。列表宫格用 `cells.columns.count` 指定 1 到 32 列，或用 `cells.columns.least` 指定有限的正列宽。

### 用按钮打开系统文件选择框

侧边栏页内的按钮可以一次选多个文件。只在表单里填一个路径，用 `Path`（Node 写 `{ path: { value: '', folder: false } }`，选目录改成 `true`）。要记住配置，在 `fuyu.settings` 用 `file` 或 `folder`。

[三按钮示例](../examples/dialog/src/index.ts)只在一页显示结果。要同时开两份侧栏，按[自己的窗口](#自己的窗口)和 [Node 清单](../examples/window-control/README.md#node-插件)改 `package.json`。在 `fuyu` 里保留 `"runtime": "node"` 和岛页 `main`，只加一条普通窗口 `plugin-window/v1`，id 为 `doc`。把 `"island/v1"` 和 `"dialog/v1"` 都并入 `uses`。

把[三按钮文案](../examples/dialog/text/)复制到插件里。给 `text/zh.toml` 加 `open = "打开两扇窗"` 和 `timeout = "选择超时"`，给 `text/en.toml` 加 `open = "Open both windows"` 和 `timeout = "Selection timed out"`。用下面这份替换 `src/index.ts`，只留一个默认导出。

Keep the island page and declare one window. The **Open both windows** button opens `doc` and `doc#two`. Each window shows its own three buttons and result.

```ts
import { definePlugin, DialogV1, IslandV1, points, view, type Surface } from '@fuyu-app/plugin'

type Live = { next: number; pending: Map<string, number>; status: Map<string, string> }
type Answer = { count: number | null } | { code: string }
type Act = 'open' | 'files' | 'folder' | 'save' | ({ source: Surface; n: number } & Answer)
const live = new WeakMap<object, Live>()
const key = (s: Surface) => JSON.stringify([s.point, s.id, s.instance ?? null])

export default definePlugin<object, Act>({
  initial: () => ({}),
  start(state) {
    live.set(state, { next: 0, pending: new Map(), status: new Map() })
  },
  view(state, surface, env) {
    if (surface.point !== points.Window) return view.button(env.text('open'), 'open')
    const status = live.get(state)!.status.get(key(surface))
    return view.column([
      view.button(env.text('files'), 'files'),
      view.button(env.text('folder'), 'folder'),
      view.button(env.text('save'), 'save'),
      ...(status ? [view.text(status)] : [])
    ])
  },
  visible(state, surface, shown) {
    if (shown) return
    const m = live.get(state)!
    m.pending.delete(key(surface))
    m.status.delete(key(surface))
  },
  act(state, act, cx) {
    if (act === 'open') {
      const island = cx.service(IslandV1)
      async function openBoth() {
        await island.open_window({ window: 'doc' })
        await island.open_window({ window: 'doc', instance: 'two' })
      }
      cx.run(openBoth(), () => undefined)
      return
    }
    const m = live.get(state)!
    const text = cx.env.text
    if (typeof act === 'string') {
      if (act !== 'files' && act !== 'folder' && act !== 'save') return
      const source = cx.surface
      if (!source || source.point !== points.Window || !cx.env.isVisible(source)) return
      const id = key(source)
      if (m.pending.has(id) || m.next === Number.MAX_SAFE_INTEGER) return
      const n = ++m.next
      m.pending.set(id, n)
      m.status.delete(id)
      const dialog = cx.service(DialogV1)
      const options = { signal: cx.signal }
      const task: Promise<string[] | string | null> = act === 'files'
        ? dialog.open_files({ multiple: true }, options)
        : act === 'folder' ? dialog.open_folder(null, options)
        : dialog.save_file({ name: text('suggested') }, options)
      cx.run(task,
        value => ({ source, n, count: value === null ? null : Array.isArray(value) ? value.length : 1 }),
        e => ({ source, n, code: e instanceof Error && 'code' in e ? String(e.code) : 'failed' }))
      return
    }
    const id = key(act.source)
    if (m.pending.get(id) !== act.n) return
    m.pending.delete(id)
    if (!cx.env.isVisible(act.source)) return
    if ('count' in act) {
      m.status.set(id, act.count === null ? text('cancelled')
        : text('selected').replace('{count}', String(act.count)))
    } else if (act.code !== 'cancelled') {
      m.status.set(id, text(act.code === 'busy' || act.code === 'timeout' ? act.code : 'failed'))
    }
  }
})
```

**哪些会存档**　[启动时](runtime.mjs#L195-L242)只取一次 `state`。[绘制和点击](runtime.mjs#L278-L294)、[任务回调](runtime.mjs#L362-L368)用的都是这个对象。用它做 `WeakMap` 的键，每份状态各有一份临时表。`view` 只读。新示例从空状态开始，序列化结果是 `{}`。

状态变动和[停止](runtime.mjs#L320-L323)时都会序列化 `state`。下次启动再清，挡不住上次存档。旧示例存的是编号、等待表和提示文字，没有真实路径。升级已有插件时，保留原来的状态类型、初始值和用户偏好。在 `start` 里只删旧示例留下的 `next`、`pending`、`status`。

**结果回哪扇窗**　`cx.run` 把结果送回 `act`，这时没有点击时的 `cx.surface`。三种按钮都带回原来的 `point`、完整 `id`、`instance` 和编号。先比编号，再删等待。隐藏只清这一窗的等待和提示，保留全插件递增的 `next`。

**用假主程序看两份**　在插件根目录另写一个 `.mjs`，和[单窗示例](../examples/dialog/test.mjs)一样用支持直接导入 TypeScript 的 Node。这次不用 `.serve`，由你[按调用 id 答复](fake.mjs#L173-L192)。`host.show()` 和 `host.hide()` 省参都指岛页 `main`。窗口要[显式传入](fake.mjs#L207-L208)，具名窗的 `#two` 已在 id 里。

```js
import { points, surface } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import plugin from './src/index.ts'

const zh = {
  open: '打开两扇窗', files: '选文件', folder: '选目录', save: '选保存位置',
  suggested: '报告 1.txt', selected: '已选 {count} 项', cancelled: '已取消',
  busy: '请先关掉上一个选择框', timeout: '选择超时', failed: '无法选择路径'
}
const host = fake(plugin, { texts: { zh, en: {} } }).start()
const a = surface(points.Window, 'doc')
const b = surface(points.Window, 'doc#two')
host.show(a)
host.show(b)
host.click(a, '选文件')
const a1 = host.calls().at(-1).id
host.click(b, '选文件')
const b2 = host.calls().at(-1).id
host.fail(b2, 'busy', 'busy')
await host.settle()
host.hide(a)
host.show(a)
host.click(a, '选文件')
const a3 = host.calls().at(-1).id
host.reply(a1, ['C:/照片/甲.png'])
await host.settle()
host.reply(a3, null)
await host.settle()
console.log(host.texts(a), host.texts(b))
host.hide(a)
host.hide(b)
host.stop()
```

**推演晚回**　A1 发起，B2 收到 `busy`，只有 B 显示「请先关掉上一个选择框」。隐藏 A，再同名重开。用户发起 A3 后，A1 才回到 `act`。旧成功、取消和错误都因编号不符被丢掉，A3 仍在等。最后用户取消 A3，A 显示「已取消」，B 的提示不变。这里的调用 id 由假主程序记录，和插件的操作编号分开。真机上若旧系统框还开着，A3 自己也可能收到 `busy`。

Keep user preferences in `state`. The counter, pending requests and messages stay in memory. Hiding a window clears only its entries. A late reply must match both the original surface and the request number.

选目录和选保存位置都返回单个路径或 `null`。建议名 `suggested` 只给文件名。这里仅显示数量。选好位置后还要另行写入，写入成功才算保存成功。见[选择框专题](../../../../docs/plugins/next/dialog.md)。

- 从按钮的 `act` 直接发起。主程序只认 10 秒内的用户动作。动作缺失、过期或缺插件身份报 `unsupported`。三个方法各最多等 300 秒，上层时限可能更短，超时报 `timeout`。
- 用户取消走成功回调，值为 `null`。已有插件选择框时新请求报 `busy`，不排队。服务或窗口不可用、界面断开可报 `not-ready`。中止传入的信号会报 `cancelled`。停用或重载会中止等待，停止后不再派发回调。
- 系统框不保证挂在发起窗口。关窗或停用后它可能还开着，关掉前其他请求仍可能报 `busy`。别自动重试，也别把旧答复交给新实例。
- 返回绝对路径。Windows 保留盘符和网络路径开头的双斜杠，如 `C:/照片/甲.png`、`//nas/共享/甲.png`。Mac 能否选文件包由系统决定，返回的 `.app` 路径不展开。超过 256 项或路径合计超过 512 KiB（UTF-8）整批报 `too-large`。对照 [Node 签名](generated/services.d.ts#L237-L240)和 [Rust 写法](../GUIDE.md#用按钮打开系统文件选择框)。

### 把文件拖出去

列表的行、宫格的格子带了 `files` 就能直接拖走，放到别的程序里以后叫一次 `on_dragged`，`cx.value` 是这些行的 id。

要从别处拖（画布上画的卡片、缩略图），在左键还按着的时候调 `DragV1`。`package.json` 的 `fuyu` 里写 `"uses": ["drag/v1"]`。

```ts
import { DragV1 } from '@fuyu-app/plugin'

// act 里，画布的 on 是 view.action('pull')
if (act === 'pull' && cx.value?.phase === 'start') {
  cx.run(cx.service(DragV1).start({ files: [state.shot] }),
    outcome => ({ pulled: outcome }),
    e => ({ pulled: String(e) }))
}
```

- 只有 `'dropped'` 算拖成功：别的程序收下了。是复制还是只要了路径不知道，所以别删用户的文件。
- `'cancelled'`：按了 Esc、松在不收文件的地方或浮屿自己的窗口上。`'not-held'`：左键没按在浮屿的窗口上。`'busy'`：上一次拖还没完。
- 路径要完整且存在，有一个不对就整次失败。只支持 Windows 和 macOS。画布在 `'click'`（松手以后）调就晚了。

### 拖入文件

普通列表和宫格都在 `view.list` 里写 `takes: true, on_files: action('dock-files')`。从 `@fuyu-app/plugin` 导入 `action`。多个列表可以共用一个动作，见[两个宫格的示例](../examples/drop-target/README.md)。

- 先核对 `cx.list`，再核对 `cx.row`。两个列表都能有 `editor`，行号只在各自的列表里唯一。多实例还要看 `cx.surface?.instance`。普通表单的 `cx.row` 是字段键，没有列表编号。
- 主程序能确认目标才给行号。空白、组头、空列表、未加载的行、过期画面或旧主程序都可能让 `cx.row == null`。不要用选中项补行号。缺列表或收到陌生编号时不要猜落点。
- 先检查 `Array.isArray(cx.value)` 和 `cx.value.every(path => typeof path === 'string')`。Windows 和 macOS 都交完整路径数组，保留分隔符、顺序和重复项。主程序不替插件读文件。

**假主程序**用 `host.dropFilesOn(bar, 'dock', 'editor', paths)` 指定行，用 `host.dropFiles(bar, 'dock', paths)` 模拟没有行号。这里的 `bar` 是示例里的窗口，`paths` 是完整路径数组。指定行时只查本次渲染里该列表自带的行，行号为空、目标不存在或不收文件会抛错。它不拉取或缓存分页，不判断旧画面、鼠标坐标或系统路径是否有效。

### 插件改自己的设置 / Change your own settings

`cx.patchSettings({ unit: 'cup', goal: null })` 把 `unit` 写成 `cup`，`goal` 恢复默认值。打包时会自动在 `uses` 记上 `own-settings/v1`。下例从 `@fuyu-app/plugin` 导入类型 `Failure`。

```ts
cx.run(cx.patchSettings({ unit: 'cup' }), () => ({ saved: true }), error => ({ failed: (error as Failure).code }))
```

- 和 [Rust 写法](../GUIDE.md#插件改自己的设置)一样，只能改自己的普通设置。整批写或整批不写。`password` 项和没声明的键是 `bad-params`。
- `cx.patchSettings` 从调用时的 `cx.env.settings` 取出要改的每一项的旧值。有一项和主程序读到的有效值对不上，整批回 `conflict`。
- 测试时可用 `new FakeBus(host)` 或 `host.applySettings(...)` 模拟写入。假主程序连重复清除也会发消息。

`cx.patchSettings` 返回 `Promise<void>`。**收到 `cx.run` 转来的成功动作就结束这笔等待，不用再等 `settingsChanged`。** 启动后，每次收到设置消息，开发包先替换 `cx.env.settings` 快照，再调 `settingsChanged(state, cx)`。回执本身不更新快照。

按[双 Dock 的清单](../examples/dual-dock/node/package.json#L26-L47)推演，乙是 `bar#b`。共用的 `screen` 默认是 `'primary'`，乙的 `b_screen` 没有默认值。

1. `cx.patchSettings({ b_screen: 'primary' })` 让乙跟随系统主屏，哪怕 `screen` 选了副屏。`cx.patchSettings({ b_screen: null })` 清掉覆盖，乙才跟随 `screen`。
2. 盘上已经没有 `b_screen` 时，用仍是 `'primary'` 的旧快照再清会回 `conflict`。快照里这一项是 `null` 时，再单独清一次，校验通过就成功，不写盘，也不发设置消息。
3. 清掉显式存成 `'primary'` 的 `screen`，写盘成功后主程序会发设置消息，`screen` 仍是 `'primary'`。像[示例](../examples/dual-dock/node/src/index.ts#L132-L142)那样，在 `settingsChanged` 里逐项比较这次和上次的选屏。有效值没变就不用换屏。

同一项建议一次只发一笔。清除期间用户又选了主屏，就把新选择单独留着。

- 设置消息不带请求编号。消息先到就按变化刷新，继续等回执。回执先到就结束本笔，消息晚到也照常刷新。两者都别盖掉新选择，也别在回调里无条件再写。
- 失败也结束本笔，显示原因。遇到 `conflict` 别重发旧请求。用当前 `cx` 核对快照和用户选择，再决定要不要调用 `cx.patchSettings`。

设置写成功，窗口还可能没移到位。见[自己的窗口](#自己的窗口)。看 `bar#b` 的 `window_changed`，漏了就用 `island.windows()` 重查 `bounds`。实际落位要在 Windows 和 Mac 上分别核对。

`cx.patchSettings` writes or resets (`null`) your plugin’s ordinary settings as one batch. Passwords and undeclared keys give `bad-params`. **Stop waiting when the promise settles.** Report failures. On `conflict`, check the current snapshot and any newer choice before deciding whether to write again.

Set `b_screen` to `'primary'` to make `bar#b` follow the system’s primary display. Clear it to inherit `screen`. Once the override is gone, clearing it again with a stale `'primary'` gives `conflict`. With `null` in the snapshot, the same reset succeeds without writing to disk or triggering `settingsChanged`.

A settings message updates `cx.env.settings` just before `settingsChanged`. Whether it arrives before or after the reply, preserve pending edits and compare both settings. Clearing an explicit default can leave both values unchanged. Check the actual window position separately on Windows and Mac.

#### 下拉打字联想 / Type-ahead choices

项上写了 `options_from` 和 `searchable: true` 时，用户打字后 `settingsOptions` 会再被问一次，`query.query` 是打的字。为空给整份候选，并把 `cx.env.settings` 里现在选中的值放进去；不为空只给匹配项，浮屿把它们并进现有候选。

For a `searchable` setting with `options_from`, `settingsOptions` is asked again while the user types, with `query.query` set. Return the full list (including the current value) when it is empty, and only the matches otherwise.

### 放进面板底栏的一行

岛上的页最外层 `view.column` 的最后一个子项写 `view.row([...], { foot: true })`，就画到面板底栏的左边，和锁、设置并排。放不下时，字、时间、图标和标签从后往前收起，按钮和菜单留着。侧边翼和旧版浮屿里照旧画在页的末尾。

### 双击一行

行里写 `on_double: action('open')`，写法和 `on` 一样，`cx.list`、`cx.row` 也一样。宫格的格子同样。

- 第一下照单击处理（选中、多选时打勾、`on`），第二下只发 `on_double`，单击的事不会再做一遍。单击不会为了等第二下而变慢。
- 多选列表里双击，会打开，同时那一行的勾变一次。`on` 和 `on_double` 都写时，先 `on` 再 `on_double`。
- 行上没有 `on` 时，回车也发 `on_double`。带 Ctrl、Shift 的点击不算双击。表格和时间线的行没有双击。
- **假主程序**用 `host.doubleTap(surface, '行 id')`，没有 `on_double` 会抛错。

### 桌面组件整张收文件

桌面组件里有 `takes: true` 的列表或宫格时，文件拖到卡片任何地方松手都收得到。松在行上照旧带行号，松在别处交给卡里第一个收文件的列表，`cx.row == null`。里面的控件自己收文件时以它们为准。没有要列的东西时放一个 `total: 0` 的列表，用 `empty` 写提示。清单不用改。开了鼠标穿透的卡和还没起来的插件收不到。假主程序用上面的 `host.dropFiles` 就能模拟。

### 自画设置块

在设置窗的插件列表里打开「标签预览」。改文字用普通表单，试颜色用插件画的按钮。运行 `fuyu plugin docs settings.page/v2` 或 `fuyu plugin docs settings.page` 查看两套完整例子。对照 [package.json](../examples/settings-view/node/package.json)、[入口](../examples/settings-view/node/src/index.ts)和 [Rust 写法](../GUIDE.md#自画设置块)。

Open Label preview from the plugin list in the settings window. Edit the text in a regular field and try a color in a custom block. Run `fuyu plugin docs settings.page/v2` for both examples.

#### 声明 / Manifest

把下面的项合进 `package.json` 的 `fuyu`，保留其他接入点。 / Merge into the existing `fuyu` object and keep other points.

```json
{
  "fuyu": {
    "runtime": "node",
    "points": [
      { "kind": "settings.page/v2", "id": "sample", "title": { "zh": "预览", "en": "Preview" } }
    ],
    "settings_groups": [
      { "id": "labels", "title": { "zh": "标签", "en": "Label" } }
    ],
    "settings": [
      { "key": "caption", "kind": "text", "section": "labels", "title": { "zh": "文字", "en": "Text" }, "default": "Fuyu", "max_length": 32 }
    ],
    "settings_blocks": [
      {
        "id": "swatch", "kind": "preview", "section": "labels", "order": 1,
        "view_id": "sample", "watch": ["caption"], "height": 144,
        "fallback": { "zh": "预览暂时不可用，上面仍能改文字。", "en": "Preview unavailable. You can still edit the text above." }
      }
    ]
  }
}
```

- 只加 `points` 时，设置窗自动补一个 `id` 和 `view_id` 都为 `sample` 的 `view` 块。仍要写 `view` 回调。Node 插件始终写 `"runtime": "node"`。
- 要指定位置且不预览草稿，可把上例的块换成 `{"id":"swatch","kind":"view","view_id":"sample","section":"labels","order":1}`。普通项和块的 `section` 填组 id。组内按 `order` 从小到大排，默认 0。`height` 填 80 到 360 之间的整数逻辑像素，超出的部分在框里滚动。`view` 不写就按内容高，插件读到的框高是 160；`preview` 不写是 160。`fallback` 可省，写时补齐非空的 `zh` 和 `en`。
- 要显示普通表单里正在改的文字，用 `preview`。`watch` 默认空，填本插件已有的非密码设置键。`view` 也能用 `watch` 跟踪变化，但没有文字替换。

A point alone gives you a `view` block with both ids set to `sample`. Provide a `view` callback and keep `"runtime": "node"`. Set `section` to a group id and `order` to an integer (ascending, default 0). Height is 80–360 logical pixels and taller content scrolls. A `view` without it grows to its content (the frame height it reads is 160); a `preview` without it is 160. Optional `fallback` needs both languages. Both kinds can watch local non-password keys. Only `preview` substitutes draft text.

#### 画面、输入和离页 / View, input and cleanup

把[中文](../examples/settings-view/node/text/zh.toml)和[英文](../examples/settings-view/node/text/en.toml)文案放到插件的 `text/`。下例只有一个入口。多页插件也要在 `view` 里用 `sample(surface)` 分流。宽高和深浅主题在 `env.frame.width`、`height`、`dark`。

Use the sample text files in `text/`. For multiple points, route `view` by surface too. Read the size and theme from `env.frame`.

```ts
import { definePlugin, points, view, type Surface } from '@fuyu-app/plugin'

const accented = new WeakSet<object>()

function sample(surface: Surface) {
  return surface.point === points.Settings && surface.id === 'sample' && surface.instance == null
}

export default definePlugin<object, 'toggle'>({
  initial: () => ({}),
  view(state, _surface, env) {
    const caption = env.settings.caption
    const text = typeof caption === 'string' ? caption : ''
    const accent = accented.has(state)
    return view.column([
      view.form({
        on: '',
        sections: [{ rows: [{
          key: 'caption', title: env.text('label'),
          control: { status: { text, tone: accent ? 'accent' : 'plain' } }
        }] }]
      }),
      view.button(env.text(accent ? 'restore' : 'highlight'), 'toggle')
    ])
  },
  act(state, action, cx) {
    const surface = cx.surface
    if (action !== 'toggle' || !surface || !sample(surface) || !cx.env.isVisible(surface)) return
    if (accented.has(state)) accented.delete(state)
    else accented.add(state)
    cx.redraw(surface)
  },
  visible(state, surface, visible) {
    if (sample(surface) && !visible) accented.delete(state)
  }
})
```

`env.settings.caption` 是已生效的值。宿主校验并保存普通表单。插件收到设置变更时走 `settingsChanged(state, cx)`。**插件收不到草稿**。`WeakSet` 里的试色不会存进插件状态。自画块可以用 `cx.patchSettings` 写回已生效的普通设置，没有丢弃表单草稿的接口。

设置窗拿到树后，只在本地把 `watch` 里当前可编辑、校验通过的字符串填到同名 `form` 行的 `control.status.text`。颜色、普通文本节点和输入框不变。密码、文件、文件夹、隐藏或禁用的项不参与，数字、布尔值和数组也不转成文字。

The plugin reads effective settings. Fuyu validates and saves the regular field. On the host, valid editable strings in `watch` replace only matching read-only status text. This excludes passwords, files, folders, hidden or disabled fields and non-string values. The plugin never receives form drafts. The temporary color stays out of saved state. A redraw neither saves nor discards a draft.

另加筛选框时，扩展动作类型为 `'toggle' | 'filter'`，补齐文案，用 `view.input({ key: 'filter', name: env.text('filter'), on: view.action('filter') })`。先核对来源和可见性，再按动作分支。筛选分支只在 `typeof cx.value === 'string'` 时取输入。每个输入框的键要唯一，设置窗会关掉自动聚焦。

`visible(state, surface, visible, cx)` 在显示时收到 `true`。离页或关窗收到 `false` 时清掉临时值，调用 `cx.watch` 返回的撤销函数停掉该页订阅。异步回调要保留原 `surface`，回来再查可见性并丢掉过期结果。重画用动作所属的 `sample`，即使块显示在其他插件页也一样。重开后，保存过的文字还在，颜色恢复。

For custom inputs, use unique keys and `view.action`. Check the surface, visibility and `cx.value` type before using input. The classic window disables autofocus. Subscribe on show, then unsubscribe and clear temporary values on hide. Keep the original surface for delayed work and ignore stale results.

#### 分页取行 / Paging

例如把状态类型换成 `{ log: { id: string; title: string }[] }`，在 `initial` 里返回 `{ log: [] }`。用 `view.list({ id: 'log', total: state.log.length })` 报总数，在 `definePlugin` 的对象里加这个方法。

For a list of entries with stable ids and titles, report the total in `view.list` and add this method to the plugin.

```ts
rows(state, surface, list, from, to, env) {
  if (!sample(surface) || list !== 'log' || !env.isVisible(surface)) return []
  return state.log.slice(from, Math.min(to, from + 60))
    .map(({ id, title }) => ({ id, title: [{ text: title }] }))
}
```

从 `from` 开始，不含 `to`。按顺序返回最多 60 行，行 id 不随排序改变。只改行内容用 `cx.onlyRowsChanged(surface, 'log')`。总数或页头变了用 `cx.redraw(surface)`。旧的 `cx.rowsChanged` 仍允许其他可见页自动重画。

Return up to 60 rows in `[from, to)`, in order. Use `onlyRowsChanged` for row content, `redraw` for a new total or header. The older `rowsChanged` allows other visible surfaces to refresh.

#### 排错 / Troubleshooting

1. 找不到块时运行 `fuyu plugin check <dir>`，按报错下标查 `fuyu.points` 和 `fuyu.settings_blocks`。最多声明 4 个不同 id 的 `settings.page/v2`。每个 `view_id` 要指向本插件的设置接入点，每个点最多配一个块。块 id 不能与普通设置键、其他块或自动补出的块重名。名字非空，不含空白或控制字符。
2. 在设置窗核对插件、分组和显示条件。插件没运行时点「启动并重试」。加载失败时看 `fallback` 并点「重试」。先查重复输入键、未知根节点和树的大小。分页出错再查列表 id、区间和行 id。
3. Windows 和 macOS 共用接口。热更新后的原地刷新还要另外确认。[离屏图](../examples/settings-view/README.md)只展示 Node 回包，原生窗口的布局、键盘和焦点要在两端实测。

Check the reported manifest entries with `fuyu plugin check <dir>`. Declare up to four distinct settings points. Use each local point at most once. Avoid collisions with setting keys and implicit blocks. Check visibility conditions, plugin status and tree validation before retrying. Windows and macOS share this API. Verify native behavior and hot reload separately from the offscreen example.

### 滑条松手 / Slider release

没绑通道的滑条只用 `on`：默认停下来交一次，`act` 里读 `cx.value`。要边拖边响应，又要知道松手那一下，就给滑条写 `bind: '名字'`，用 `cx.livePut(名字, 递增的 seq, 值)` 送当前值（没送过值的滑条拖不动），再实现 `drive`。`finalValue` 是 `true` 的那次就是松手；只有这次做完会重画和存状态。松手时 `on` 不是 `""` 的话还会再交一次。

A bound slider calls `drive` while it moves, and once with `finalValue` set to `true` on release. Push a value with `cx.livePut` first, or the slider cannot be dragged.

```js
start(state, cx) { cx.livePut('level', 1n, state.level) },
view: state => view.slider({ name: 'Level', min: 0, max: 100, step: 1, value: state.level, bind: 'level', on: '' }),
drive(state, name, value, finalValue) {
  if (name === 'level' && finalValue) state.level = value
}
```

## 3. 调用和订阅 / Calls and subscriptions

打包时从源码认出 `cx.service`、`cx.watch` 和 `cx.patchSettings` 用到的服务，补进打包的清单。手写的保留，只补不删。服务名是运行时拼出来的，或订阅写在依赖包里，就要自己写进 `fuyu.uses`。主程序拒绝调用和订阅清单外的服务，错误码是 `undeclared`，说明里写着该补哪个名字。自己 `provides` 的服务、`own-settings/v1` 和 `services/v1` 不用声明。这不是权限，没有弹窗。

The build adds the services it sees in `cx.service`, `cx.watch` and `cx.patchSettings` to the packed manifest and keeps what you wrote. Add names chosen at run time, or used inside dependencies, to `fuyu.uses`. Fuyu refuses calls and subscriptions to anything else with the code `undeclared`, naming what to add. Your own `provides`, `own-settings/v1` and `services/v1` need no entry. This is not a permission prompt.

```ts
import { definePlugin, TimerV1, view } from '@fuyu-app/plugin'

export default definePlugin<{ time: string }, string>({
  initial: () => ({ time: '' }),
  start(_, cx) {
    const timer = cx.service(TimerV1)
    cx.run(timer.methods.now(), t => String(t.unixMs), err => String(err))
    const off = cx.watch(TimerV1.events.clock, null, t => String(t.unixMs), err => err.code)
    cx.onDispose(off)
  },
  view: state => view.text(state.time),
  act(state, time) { state.time = time }
})
```

回调同步执行。用 `cx.run` 把 Promise 结果送成新动作，`cx.post` 排入一个动作。停止时 `cx.signal` 中止，`cx.onDispose` 倒序清理。`cx.env.time()` 一次取 `unixMs`、`localMs`、`utcOffsetMinutes`。偏移量来自启动消息，在收到 `TimerV1` 的 `now` 答复或 `clock` 信号时更新。用 `unixMs` 表示时刻，`localMs` 只用来算当地日期。持续时间用毫秒。

Keep lifecycle callbacks synchronous. Route Promise results through `cx.run` and enqueue actions with `cx.post`. Stop aborts `cx.signal` and runs disposal callbacks in reverse order. `cx.env.time()` samples the clock once. The UTC offset starts with the host value and updates on timer replies or clock signals. Use `unixMs` for instants, `localMs` for calendar calculations and milliseconds for durations.

- `methods`、`states`、`events` 互相独立。`cx.service(TimerV1).now()` 也能调用方法。`cx.watch` 返回撤销函数，接收事件的回调第二个参数有 `watch` 和 `seq`。 / Queries, state and events have separate namespaces. `watch` returns an unsubscribe function. Callbacks get the subscription and sequence numbers.
- `cx.watch` 的第四个参数是失败回调 `(failure, { watch, retrying }) => 动作`。`retrying` 为 `true` 时主程序会重连，保留原订阅。为 `false` 时订阅已结束。单条消息解码失败时没有这个字段，订阅仍在。
- 第五个参数是缺失事件的回调 `({ watch, from, to }) => 动作`。缺失范围包含两端。可以重新读取当前数据，后续事件仍会送达。两个回调都可以省略，或返回 `undefined` 跳过动作。
- 在 `start` 用 `cx.provide(契约, 实现)` 注册服务，并写入 `fuyu.provides`。实现接收请求和上下文，可以返回 Promise。流式方法用 `cx.part(value)`，调用方传 `{ onPart, signal }`。停止工作时监听 `cx.signal`。无参信号用 `cx.publish(信号, 值)`，带参信号用 `cx.publish([信号, 参数], 值)`。 / Register providers in `start` and list them in `fuyu.provides`. Implementations receive a request and context and may return a Promise. Send stream parts with `cx.part`. Callers pass `onPart` and an optional abort signal. Publish unfiltered signals with `cx.publish(signal, value)` and filtered signals with `cx.publish([signal, param], value)`.
- `ProcessV1.run` 和 `HttpServerV1.pending` 按普通方法调用。答复较大时，开发包会收齐各段并核对段数。直接 `await` 就能拿到完整结果。
- 64 位字段和编号都用 `bigint`。数据库的 `1n` 是整数，`1` 是浮点数。图片和二进制用 `Uint8Array`。`await cx.blobs.read({ blob: id }, { release: true })` 分段读完并释放自己持有的 blob，默认限 64 MiB。借来的不要释放。 / Use `bigint` for 64-bit fields and ids. SQL distinguishes integer `1n` from real `1`. Use `Uint8Array` for binary data. The blob reader fetches chunks and optionally releases owned blobs, even on failure. Its default limit is 64 MiB. Keep release off for borrowed blobs.

同时拿到多个自己的 blob，用 `cx.blobs.withOwned(ids, async () => ...)` 包住整个任务。任务失败也会逐个释放。借来的编号不放进去。读剪贴板历史的大记录用 `HistoryV1.methods.get_part` 对应的客户端方法。文字和 HTML 分开读，`offset` 从 `0n` 开始，下次传答复里的 `next`。没有下一段就结束。

### 自己定义服务 / Your own service

别的插件（Rust 或 Node）能调你的方法、订阅你的状态和事件。服务名写成 `@作者/名字/v1`，提供方写进 `fuyu.provides`，调用方写进 `fuyu.uses`。用 `defineService` 声明。Windows 和 macOS 都支持。

Declare a service that Rust and Node plugins can share. Name it `@author/name/v1`, list it in `fuyu.provides` or `fuyu.uses`, and declare it with `defineService`. Works on Windows and macOS.

```ts
import { defineService } from '@fuyu-app/plugin'

type Room = {
  methods: { add: [{ by: number }, { total: number }], tail: [{ since: number }, string, true] }
  states: { total: [null, { total: number }] }
  events: { moved: [{ room: string }, boolean] }
}
export const RoomV1 = defineService<Room>('@demo/room/v1', {
  methods: { add: {}, tail: { stream: true, budgetMs: 120000 } },
  states: { total: {} },
  events: { moved: { param: true } }
})
```

- 类型里方法写 `[参数, 返回]`，流式方法再加一个 `true`。状态和事件写 `[订阅参数, 值]`。没有就写 `null`。第二个实参把名字列给运行时，漏写或多写会过不了类型检查。/ Methods are `[request, answer]`, plus `true` for streams. Signals are `[param, value]`. The second argument repeats the names for the runtime.
- 之后和系统服务一样：`cx.provide(RoomV1, 实现)`、`cx.service(RoomV1).add({ by: 1 })`、`cx.watch(RoomV1.states.total, null, …)`、`cx.publish(RoomV1.states.total, 值)`。
- 数据按 JSON 原样传，不做字段检查，收到别人的参数要自己核对。对方是 Rust 时字段名按它的结构体写（通常是下划线小写）。不要放值为 `undefined` 的字段。/ Values travel as plain JSON without field checks, so validate what you receive and avoid `undefined` fields.
- 超过 2^53 的整数收到时是 `bigint`。带参订阅按参数的 JSON 文本匹配，别用小数。
- 在实现里改了状态，再 `cx.post(动作)` 一下，画面和存档才会更新。/ After changing state inside a provider, post an action so the view and saved state update.
- 提供方停用或没装，调用回 `not-ready`。两个插件提供同一个名字时只认排在前面的那个（一般是先装的）。/ A missing or disabled provider yields `not-ready`. With two providers, the earlier one wins.
- 打包时会提示「认不出动态调用的服务」，确认 `fuyu.uses` 写全了就行。

完整的两插件互调见[示例](../examples/service-call/README.md)。测试里用 `host.serve(RoomV1, 实现)` 扮演提供方，用 `host.emit` 发信号。

### 带参信号与 AI 会话实时流 / Filtered signals and live AI streams

`TranscriptV1`（`agents.transcript/v1`）和 `ControlV1`（`agents.control/v1`）在 Windows 和 macOS 上完全一致，没有平台不支持的项。运行期需要会话提供方插件已启用；提供方未启用报 `not-ready`，旧提供方未实现新方法报 `unsupported`。

- **订阅实时流与读工具输出**：按 `{ agent, id }` 订阅单个会话的 `TranscriptV1.events.stream`（流式片段 `Piece`：`phase` 为 `'delta' | 'done' | 'abort'`，`replace` 为真时整段替换）和 `TranscriptV1.events.appended`（新落盘的 `Entry`），离开会话时调用撤销函数退订。单条工具输出调 `cx.service(TranscriptV1).tool_output({ agent, id, callId, maxBytes })`。
- **新建会话**：先调 `cx.service(ControlV1).new_session_options({ device })` 取可选目录 `dirs`、代理 `agents` 和限流 `limits`，再调 `start_session({ agent, dirId, text, permissionMode, effort, clientId })`。
- **发送带参信号**：提供方插件发带参状态或事件时传元组 `cx.publish([TranscriptV1.events.stream, { agent, id }], piece)`（也可传 `{ ...TranscriptV1.events.stream, param: { agent, id } }`）；缺参数或参数字段不符会当场抛 `bad-params`。假主程序用 `host.serve(TranscriptV1, ...)`、`host.serve(ControlV1, ...)` 模拟方法，用 `host.emit(TranscriptV1.events.stream, piece, { agent, id })` 按参数投递事件。

```ts
const key = { agent: 'claudeCode', id: 'sess-1' }
const off = cx.watch(TranscriptV1.events.stream, key, piece => ({ piece }))
cx.onDispose(off)
cx.run(cx.service(TranscriptV1).tool_output({ ...key, callId: 'call-1', maxBytes: 65536 }), out => ({ out }))
```

### 计时、番茄钟、倒数日与世界时钟 / Timers, pomodoro, countdowns and world clocks

从 `@fuyu-app/plugin` 导入 `TimersV1`（`timers/v1`）、`PomodoroV1`（`pomodoro/v1`）、`CountdownsV1`（`countdowns/v1`）、`WorldClocksV1`（`world-clocks/v1`），按需写进 `fuyu.uses`。Windows 和 macOS 完全一致，没有不支持的平台；运行期需启用对应的提供方插件，未装或未启用时回 `not-ready`。**目前还没有任何插件提供这四个服务**：可以照着写代码和测试，装到主程序里调用只会一直回 `not-ready`。

- **共享计时 `TimersV1`**：`list()`、`start({ kind: 'countdown', durationMs: 1500000n, hidden: true })`（秒表传 `{ kind: 'stopwatch' }`）、`pause({ id })`、`resume({ id })`、`extend({ id, byMs })`、`remove({ id })`、`dismiss_ringing()`、`adopt({ timers })`，事件 `TimersV1.events.changed` 与 `TimersV1.events.due`。毫秒和时间戳都是 `bigint`。最多 12 条（超限回 `limit`），时长 1 秒到 24 小时（越界回 `bad-duration`）；插件只能操作自己建的计时，动别人的回 `not-found`（`remove` 回 `false`）。
- **只读聚合 `PomodoroV1`、`CountdownsV1`、`WorldClocksV1`**：分别调 `status()` / `today()`、`list()` / `primary()`、`cities()` / `focused()`，并订阅各自的 `events.changed`（状态、日期或城市变化时才推，不每秒广播）。测试用 `host.serve(PomodoroV1, { status: () => snap, today: () => day })` 等模拟调用，用 `host.emit(PomodoroV1.events.changed, snap)` 推事件。

```ts
import { CountdownsV1, PomodoroV1, TimersV1, WorldClocksV1 } from '@fuyu-app/plugin'

cx.onDispose(cx.watch(PomodoroV1.events.changed, null, status => ({ status })))
cx.run(Promise.all([
  cx.service(TimersV1).list(),
  cx.service(CountdownsV1).primary(),
  cx.service(WorldClocksV1).focused()
]), ([timers, countdown, clock]) => ({ timers, countdown, clock }))
```

### 窗口可见时每秒读一次 / Sample while visible

沿用[选屏示例的清单](../examples/taskbar-screen/node/package.json)和[文案](../examples/taskbar-screen/node/text/)。接入点只取岛页 `main` 和窗口 `strip`，保留 `display` 设置。下面是精简的 `src/index.ts`。用户点开窗口后，上行显示已用内存，下行显示下载速度。

在 `package.json` 的 `fuyu` 里合并 `"uses": ["island/v1", "timer/v1", "sysinfo/v1"]`。`island/v1` 用来开窗，保留列屏按钮时再加 `"screen/v1"`。

Use the [sample manifest](../examples/taskbar-screen/node/package.json) and text files. Add `timer/v1` and `sysinfo/v1` to `fuyu.uses`. This entry opens `strip` from `main` and shows two readings.

```ts
import { definePlugin, IslandV1, points, surface, SysinfoV1, TimerV1, view,
  type Context, type Surface, type System } from '@fuyu-app/plugin'

const target = surface(points.Window, 'strip')
const matches = (s: Surface) => s.point === target.point && s.id === target.id && s.instance == null
const id = 'strip.sample'
type Reading = System.MachineSysinfoBaseReading
type Act = 'open' | { visit: number; awake: boolean } | { tick: number }
  | { timer: boolean; ok: boolean } | { round: number; value: Reading | null }

class Live {
  offScreen: (() => void) | undefined
  offDue: (() => void) | undefined
  visit = 0
  round = 0
  armed = false
  switching = false
  busy = false
  value: Reading | null = null

  set(on: boolean, cx: Context<Act>) {
    if (on !== !!this.offDue) {
      const tick = ++this.round
      this.value = null
      this.offDue?.()
      this.offDue = on ? cx.watch(TimerV1.events.due, null,
        d => d.id === id ? { tick } : undefined) : undefined
    }
    if (this.switching || this.armed === on) return
    this.switching = true
    const timer = cx.service(TimerV1).methods
    const task = on ? timer.every({ id, millis: 1000n }) : timer.cancel({ id })
    cx.run<boolean | null>(task, () => ({ timer: on, ok: true }), () => ({ timer: on, ok: false }))
  }

  hide(cx: Context<Act>) {
    this.offScreen?.()
    this.offScreen = undefined
    this.set(false, cx)
  }
}

const live = new WeakMap<object, Live>()
export default definePlugin<object, Act>({
  initial: () => ({}),
  start(state) { live.set(state, new Live()) },
  visible(state, s, shown, cx) {
    const m = live.get(state)!
    if (!matches(s) || shown === !!m.offScreen) return
    if (!shown) return m.hide(cx)
    const visit = ++m.visit
    m.offScreen = cx.watch(SysinfoV1.states.displays_awake, null,
      d => ({ visit, awake: d.awake === true }), () => ({ visit, awake: false }))
  },
  act(state, a, cx) {
    const m = live.get(state)!
    const visible = cx.env.isVisible(target)
    if (a === 'open') {
      cx.run(cx.service(IslandV1).open_window({ window: target.id }), () => undefined)
    } else if ('visit' in a) {
      if (a.visit === m.visit && m.offScreen) m.set(visible && a.awake, cx)
    } else if ('timer' in a) {
      m.switching = false
      m.armed = a.timer && a.ok
      if (a.timer !== !!m.offDue) m.set(!a.timer, cx)
    } else if ('tick' in a) {
      if (!visible || !m.offDue || a.tick !== m.round) return
      cx.redraw(target)
      if (!m.armed || m.switching || m.busy) return
      m.busy = true
      const round = m.round
      const task = cx.service(SysinfoV1).methods.base({ memory: true, network: true })
      cx.run(task, value => ({ round, value }), () => ({ round, value: null }))
    } else {
      m.busy = false
      if (visible && m.offDue && a.round === m.round) {
        m.value = a.value
        cx.redraw(target)
      }
    }
  },
  view(state, s, env) {
    if (!matches(s)) return view.button(env.text('open'), 'open')
    const r = live.get(state)?.value
    const ram = r?.memoryUsedBytes
    const down = r?.network?.downBytesPerSec
    return view.column([
      view.text(ram == null ? 'RAM —' : `RAM ${ram / 1048576n} MiB`, { size: 'xs' }),
      view.text(down == null ? '↓ —' : `↓ ${down} B/s`, { size: 'xs' })
    ], { gap: 'none' })
  },
  stop(state, cx) {
    const m = live.get(state)!
    m.hide(cx)
    if (m.switching && !m.armed) cx.run(cx.service(TimerV1).cancel({ id }), () => undefined)
  }
})
```

- **开停**。先等 `displays_awake` 报亮屏，再订 `due`，最后调 `every`。定时器 id 是插件内共用的字符串，长 1 到 128 字节。熄屏退订 `due`，用原 id 调 `cancel`，保留亮屏订阅。隐藏时两路都退掉。退订函数只停消息。`cancel` 回 `false` 也表示已经没有这条定时。
- **快速重开**。`switching` 让开表和停表逐个完成。插件停止时若登记还没回，就直接发撤销请求。别依赖 `stop` 之后的异步回调。示例不自动重试失败的定时器调用。
- **慢回包**。生命周期回调保持同步。`base` 的成功和失败都经 `cx.run` 送回动作，上一笔没结束就跳过这一秒。停表不会取消已发出的 `base`。`visit` 区分每次开窗，`round` 区分亮灭前后。旧读数回来只清 `busy`。只在仍可见且轮次相同时更新。
- **重画和保存**。`act` 默认刷新可见页。用 `cx.redraw(target)` 限定这次重画。临时读数和限长曲线放 `WeakMap`。SDK 会比较 `state` 的 JSON，变化才发存档。选屏和单位放清单设置。
- **读数**。`millis`、`due.seq`、内存字节数 `memoryUsedBytes` 和 `memoryTotalBytes`、网速 `network.downBytesPerSec` 和 `network.upBytesPerSec` 都用 `bigint`。网速已经是字节/秒。CPU 无近期样本时会先采约 200 毫秒，网速没有前次计数时先留空。用 `== null` 同时查 `undefined` 和 `null`，保留真的 `0n`。要温度再传 `cpuTemperature: true`。`cpuTemperature.sensorC` 和 `cpuTemperature.zoneC` 都可能缺失，Mac 两项都空。

Subscribe before starting the timer. Cancel by id when dark and unsubscribe from both signals on hide. Skip ticks while a read is pending and ignore stale replies. Keep samples outside saved state. Rates are bytes per second. A first sample can lack a network baseline. Show a dash for missing values and keep real zeros.

**放在哪、何时重开**

- Windows 横向任务栏用 `"window": "taskbar"`。`screen` 填 `primary`（默认）、`all`（每块带横向任务栏的屏幕各放一条）或 `screen/v1` 的显示器 id，`screen_setting` 指向优先读取的字符串设置。同一块屏的同一个位置才互斥，不同屏幕互不冲突。`all` 里拔掉的屏幕收起，插回来再出现；单独指定的屏幕断开时暂用主屏，不改设置，接回再回去。别传 `instance` 或 `at`。主动隐藏仍占位，关闭才释放。见[选屏示例](../examples/taskbar-screen/README.md)。
- 小条已经显示过，任务栏短时消失时，主程序会收起并继续等它回来。按 `visible` 回调停采和恢复，不要反复开窗。首次打开可能报 `busy`、`not-found` 或 `unsupported`。
- 清单加 `"auto_open": true` 后，浮屿启动且插件就绪时自动出现。用户手动关掉过的不再自己回来，直到用户再次手动打开。保留岛页按钮，主动重新显示仍需用户触发。Mac 没有这种小条（报 `unsupported`），改用下节的普通窗口，或从[菜单栏项目](../examples/menu-item/node/)打开弹窗。布局和恢复要在真机确认。

Each Windows display has one horizontal taskbar slot; strips on different displays do not conflict. Set `screen` to `"primary"`, `"all"`, or a `screen/v1` display id, and `"auto_open": true` to restore on startup unless closed by the user. Unplugged displays hide their strip and reappear when plugged back in. macOS returns `unsupported`.

### 多屏任务栏小条与启动自动出现 / Multi-screen taskbar strips and auto-open

在 `package.json` 的 `fuyu` 里声明 `screen` 和 `auto_open`：

```json
{
  "fuyu": {
    "runtime": "node",
    "uses": ["island/v1"],
    "points": [
      { "kind": "island.page/v2", "id": "main", "title": { "zh": "示例", "en": "Demo" } },
      { "kind": "plugin-window/v1", "id": "strip", "window": "taskbar", "width": 160, "screen": "all", "auto_open": true, "title": { "zh": "小条", "en": "Strip" } }
    ]
  }
}
```

最短的 `src/index.ts`（Windows 每块屏自动出现；用户点关闭后下次重启不再自己回来，再点打开即恢复；macOS 返回 `unsupported`）：

```ts
import { definePlugin, IslandV1, view } from '@fuyu-app/plugin'

type State = { error: string }
type Act = 'open' | 'close' | { error: string }
const code = (e: unknown) => ({ error: e && typeof e === 'object' && 'code' in e ? String(e.code) : '' })

export default definePlugin<State, Act>({
  initial: () => ({ error: '' }),
  view(state, s, env) {
    if (s.id === 'strip') return view.text(`${env.frame.width}×${env.frame.height}`)
    return view.column([
      view.button(env.text('open'), 'open'),
      view.button(env.text('close'), 'close'),
      ...(state.error ? [view.text(state.error)] : [])
    ])
  },
  act(state, act, cx) {
    if (typeof act === 'object') { state.error = act.error; return }
    state.error = ''
    const island = cx.service(IslandV1)
    const task = act === 'open' ? island.open_window({ window: 'strip' }) : island.close_window({ window: 'strip' })
    cx.run(task, () => undefined, code)
  }
})
```

### 自己的窗口

用 `fuyu plugin docs island` 或 `fuyu plugin docs IslandV1` 查。把下面两项合进 `package.json` 的 `fuyu`，保留原有的岛页。

```json
{
  "uses": ["island/v1"],
  "points": [
    { "kind": "plugin-window/v1", "id": "doc", "title": { "zh": "文档", "en": "Document" } }
  ]
}
```

默认和具名实例都用 `open_window`。`open_instance` 是 Rust 的方法。下面用岛页按钮打开两份。按钮文案在 `text/zh.toml` 写 `open = "打开两扇窗"`，在 `text/en.toml` 写 `open = "Open both"`。

```ts
import { definePlugin, IslandV1, points, view } from '@fuyu-app/plugin'

type Act = 'open' | { status: string }
export default definePlugin<{ status: string }, Act>({
  initial: () => ({ status: '' }),
  start(state) { state.status = '' },
  view(state, surface, env) {
    if (surface.point === points.Window) return view.text(surface.id)
    return view.column([view.button(env.text('open'), 'open'), view.text(state.status)])
  },
  act(state, action, cx) {
    if (action !== 'open') {
      state.status = action.status
      return
    }
    const island = cx.service(IslandV1)
    async function openBoth() {
      await island.open_window({ window: 'doc' })
      await island.open_window({ window: 'doc', instance: 'two' })
      return island.windows()
    }
    cx.run(openBoth(), all => ({ status: all.map(w => w.id).join(', ') }), e => ({ status: String(e) }))
  }
})
```

开窗时 `window` 只填清单 id。画窗口时用 `surface.id` 区分 `doc` 和 `doc#two`。只关第二扇用 `island.close_window({ window: 'doc#two' })`，隐藏用 `island.update_window({ id: 'doc#two', visible: false })`。同样用 `cx.run` 接结果。

示例只在打开后查一次。要跟踪变化，在 `start` 里订阅 `IslandV1.events.window_changed`，用 `cx.onDispose` 退订。隐藏仍占名额。开抢焦点的窗、恢复显示和开启点穿需要用户操作，后台开小窗见下一段。移动后看事件里的 `info.bounds`，取消或漏事件后重查 `island.windows()`。见[两种写法和平台限制](../GUIDE.md#自己的窗口)和[完整的 Node 示例](../examples/window-control/src/index.ts)。

#### 用自己的网页画窗口

一扇普通窗口直接显示包里的 HTML，React、Vue、编辑器库都能用。代价是内存：普通页面开着时，Mac 约多占 52 MB，Windows 约 165 MB，关掉就还回去。组件画得出来的先用组件。Fuyu Next 0.1.4 起支持。

##### 写清单

```json
{
  "kind": "plugin-window/v1",
  "id": "page",
  "title": { "zh": "便签板", "en": "Notes" },
  "page": "assets/page/index.html",
  "page_by_choice": true
}
```

| 键 | 写什么 |
|---|---|
| `page` | `assets/<文件夹>/<名字>.html`。页面只读得到这个文件夹里的文件 |
| `page_by_choice` | 写 `true` 就带两套界面：默认画你的 `view`，用户在插件设置里打开「用网页界面」才换。不写就只有网页 |
| `min_fuyu` | 写 `"0.1.4"`。更早的版本不认识 `page`，会照旧画你的 `view` |

再用 `open_window` 在用户操作里打开。后台打开报 `unsupported`。

##### 页面里能用的

页面里有一个 `window.fuyu`：

| 写法 | 作用 |
|---|---|
| `fuyu.send(值)` | 发给插件，能转成 JSON 就行，一条不超过 256 KB |
| `fuyu.on(值 => {})` | 收插件发来的，返回退订函数。订阅之前到的先攒着，最多 64 条 |
| `fuyu.onLook(外观 => {})`、`fuyu.look` | 深浅、对比度、语言、颜色、字体，换了会再叫 |

颜色用 CSS 变量，换配色时自动跟着变：`--fuyu-base`、`--fuyu-card`、`--fuyu-text`、`--fuyu-dim`、`--fuyu-accent`，字体是 `--fuyu-font`。`<html>` 上还有 `data-look="dark"` 或 `"light"`。

##### 插件这边

在 `start` 里收，用 `send_to_page` 回。`window` 是收到的那条里的编号。两套界面共用插件里的同一份数据。

```ts
cx.watch(IslandV1.events.page_message, null, message => ({ page: message.data, window: message.window }))

cx.run(cx.service(IslandV1).send_to_page({ window: action.window, data: { notes: state.notes } }), () => 'done')
```

完整例子见 [web-page](examples/web-page/README.md)。

- 页面发来的消息不算用户操作。开窗、抢焦点这类事，放在组件的按钮上。
- 换两套界面时插件不会收到通知。没换成网页时 `send_to_page` 报 `unsupported`。

##### 键盘和读屏

- 窗口到最前时键盘自动交给页面。要直接能打字，就给输入框写 `autofocus`。
- Esc 和 Cmd / Ctrl+W 关窗，输入法正在组字时 Esc 只取消组字。页面自己要用 Esc，就在处理时调 `event.preventDefault()`。
- 按钮、输入框用真的 `<button>`、`<input>`，写好名字，读屏才念得出来。

##### 限制

| 项 | 限制 |
|---|---|
| 放在哪 | 只有普通窗口。不能同时写 `hide_from_capture` 和 `click_through` |
| 几扇 | 一个插件 1 扇，所有插件合起来 3 扇，满了报 `busy` |
| 联网 | 外网的请求、图片、脚本都会被拦，也不能用 `eval`。要联网让插件去取，库打包进文件夹 |
| 设备 | 摄像头、麦克风、定位和下载一律拒绝。外部链接交给系统浏览器 |
| 存数据 | 关掉、隐藏窗口或停用插件，页面立刻销毁，`localStorage` 也不留 |
| 文件 | 单个不超过 64 MB，支持中文等 UTF-8 文件名，不要含 `?`、`#`、`%`、`:`、`\` |

写错 `fuyu plugin check` 会报。Windows 上缺 WebView2 时，窗口里会说明并给微软的下载按钮，不用自己处理。

A normal window can show an HTML page from your package. Set `page` on the point (add `page_by_choice` to keep your `view` as the default and let the user switch), talk with `fuyu.send` and `fuyu.on`, and use the `--fuyu-*` variables for colors. The page has no network, camera, microphone, location or downloads, and it is destroyed when the window closes, so keep data in the plugin.

#### 用原生页面画窗口

要自己的布局和交互，又不想为一个浏览器付内存，就用原生页面：用 TSX 写，由 [NSH](https://nsh.dev) 换成系统控件画。普通的列表页开着时，Mac 约多占 27 MB，Windows 约 69 MB，是网页窗口的一半左右。**用得上现成网页库就选网页，其余选原生页面。**

**还在试用**：只有官方插件和用开发者模式加载的插件能用，且目前只支持 Windows x64 和 Apple 芯片 Mac；从市场或本地 `.fuyu` 文件装的第三方插件，以及其他系统，都会退回画 `view`，所以窗口的 `view` 也要写好。Fuyu Next 0.1.5 起支持：在「设置 → 更多 → 开发者」打开「开发者模式」，再用 `fuyu plugin dev` 加载插件就能看到。用户第一次打开页面时，浮屿会下载一个小程序，Mac 约 8 MB，Windows 约 13 MB，只下这一次；带 `"page_by_choice": true` 的窗口在离线下载失败、取消或打开失败时，用户可在窗口里直接点「改用普通界面」切回 `view`。

##### 准备

装 NSH 的命令行，版本要用 0.12.0，装了更新的会报「太新」。

macOS：

```bash
curl -fsSL https://nsh.dev/install.sh | NSH_VERSION=v0.12.0 sh
```

Windows（PowerShell）：

```powershell
$env:NSH_VERSION='v0.12.0'; irm https://nsh.dev/install.ps1 | iex
```

装在别处，就把程序的路径写进环境变量 `FUYU_NSH`。

##### 写清单

```json
{
  "kind": "plugin-window/v1",
  "id": "board",
  "title": { "zh": "便签板", "en": "Notes" },
  "native_page": "page/main.tsx",
  "page_by_choice": true
}
```

| 键 | 写什么 |
|---|---|
| `native_page` | TSX 源码的路径，单独放一个文件夹。不能和 `page` 一起写 |
| `page_by_choice` | 写 `true` 就带两套界面：默认画你的 `view`，用户在插件设置里打开「用原生页面」才换 |
| `min_fuyu` | 写 `"0.1.5"`。更早的版本不认识 `native_page`，会照旧画你的 `view` |

##### 写页面

`page/main.tsx`：

```tsx
import { mount, signal, Text, View } from 'nsh'
import { Input } from 'nsh/base'
import { fuyu } from './fuyu'

const notes = signal<string[]>([])
const draft = signal('')

function add() {
  fuyu.send({ add: draft() })
  draft.set('')
}

mount(() => (
  <View class="bg-background" style={{ flex: 1, padding: 20, gap: 12 }}>
    <Input
      autoFocus
      accessibilityLabel="写一张便签"
      class="bg-card text-foreground"
      value={draft()}
      onChange={({ value }) => draft.set(value)}
      onSubmit={add}
      submitBehavior="submit"
    />
    <Each of={notes()}>{note => <Text class="text-foreground">{note()}</Text>}</Each>
  </View>
))

fuyu.on<{ notes: string[] }>(said => notes.set(said.notes))
fuyu.send({ hello: true })
```

- 先跑一次 `fuyu plugin check`：它补上 `page/` 里缺的 `fuyu.ts`、`nsh.json`、`tsconfig.json`，编辑器从这时起认得类型，再检查类型、试编一遍。检查类型用你装好的那份 TypeScript。
- `fuyu plugin build` 把页面编进包里，清单里的路径自动换掉。`fuyu plugin dev` 会盯着 `page/`。
- `page/fuyu.ts` 打包时会换成最新的，不要改。`.nsh/` 是 NSH 自己生成的，别提交。

##### 页面里能用的

| 写法 | 作用 |
|---|---|
| `fuyu.send(值)` | 发给插件，能转成 JSON 就行，一条不超过 256 KB，超了不发 |
| `fuyu.on(值 => {})` | 收插件发来的，返回退订函数。订阅之前到的先攒着，最多 256 条 |
| `fuyu.look`、`fuyu.onLook(外观 => {})` | 深浅、对比度、语言、颜色、字体。`look` 会变，要在界面里直接读 |
| `fuyu.close()` | 关掉这扇窗口 |

插件那头和网页窗口一模一样：`page_message` 收，`send_to_page` 回，见[用自己的网页画窗口](#用自己的网页画窗口)。页面脚本按普通 JSON 解析数字，超过 `2^53 - 1` 的 `bigint` 请转成十进制字符串再发。

- 第一次打开要先下载小程序时，`open_window` 在下载进度窗显示出来后就回成功，不等下载完。页面能收消息之前，`send_to_page` 报 `not-ready`（下载中、用户取消、没下载成都是它）；页面启动失败或意外关闭，两个调用都报 `failed`；版本不合或当前画的是普通界面，`send_to_page` 报 `unsupported`。窗口还开着时再调一次 `open_window`，会重新下载或重新打开页面。等页面自己发来第一条 `page_message` 再回话最稳。

##### 颜色、图片和输入

- **颜色**用类名，换配色时自动跟着变：`bg-background`、`bg-card`、`bg-primary`、`bg-secondary`、`text-foreground`、`text-muted-foreground`、`text-primary-foreground`、`border-border`。写错的类名 `check` 会提醒。
- **图片**放在 `page/` 里 `import` 进来，用 `<Image src={图} />`。单色图标要写 `tintColor`，不写就是黑的，深色下看不见。
- **输入框**按回车默认会失去焦点，要接着打就写 `submitBehavior="submit"`。
- **读屏**的名字写 `accessibilityLabel`，图片、输入框和只有图标的按钮都要写。

##### 限制

| 项 | 限制 |
|---|---|
| 放在哪 | 只有普通窗口。不能写 `hide_from_capture`、`click_through`、`topmost` |
| 几扇 | 和网页窗口合着算：一个插件 1 扇，所有插件合起来 3 扇 |
| 能用的模块 | 只有 `nsh` 和 `nsh/base`。富文本和代码编辑器、终端、图表用不了 |
| 系统能力 | 不能联网、读写文件、打开链接，要用就让插件去做，再发给页面 |
| 大小 | 脚本最多 2 MiB，内存 64 MB，一次算超过 2 秒会被停掉 |
| 存数据 | 关掉、隐藏窗口页面就销毁，要留的东西发给插件存 |

##### 版本对不上时

NSH 保证旧页面在新版上照常跑，所以浮屿升级后一般不用重新打包。页面比浮屿新，或者旧到不再支持时，带两套界面的退回你的 `view`，只有原生页面的会在窗口里写明该更新谁。

完整例子见 [native-page](examples/native-page/README.md)。

A normal window can show a page written in TSX and drawn with system controls by [NSH](https://nsh.dev), at about half the memory of a web page. Install the `nsh` command, version 0.12.0, point `native_page` at the source, and `fuyu plugin build` checks and packages it. Talk with `fuyu.send` and `fuyu.on` from the generated `page/fuyu.ts`, and use classes such as `bg-card` for colors. Fuyu Next has it from 0.1.5, on trial: only official plugins and ones loaded in developer mode get it, others draw their `view`.

#### 不让截屏、录屏和投屏拍到

放密码、验证码的窗口或桌面卡，在 `points` 的那一项上加 `"hide_from_capture": true`（只对 `plugin-window/v1` 和 `widget/v2` 有效）。已经开着的窗也能改：

```ts
const island = cx.service(IslandV1)
cx.run(island.update_window({ id: 'code', hide_from_capture: true }), () => ({ hidden: true }), () => ({ hidden: false }))
```

系统做不到或设置失败时不会装作生效：带键的窗口开窗报 `unsupported`，`update_window` 报 `unsupported`，带键的桌面卡不画内容且 `list_widgets` 里 `hide_from_capture_failed` 为真。macOS 15 起一律做不到。想在那里也能开窗，清单别写键，成功之后才画真内容。假主程序里自己写的 `update_window` 实现想模拟做不到，就抛 `unsupported`。

它挡不住相机翻拍、采集卡、镜像到电视或投影仪的画面等，完整清单见 [Rust 指南的同一节](../GUIDE.md#不让截屏录屏和投屏拍到)。

`hide_from_capture` is `unsupported` on macOS 15 and later.

#### 后台开不抢焦点的小窗

定时器到点、前台软件变化、划词这些回调里照样调 `island.open_window`。没有用户操作时浮屿只开窗，不抢键盘焦点；用户点进去才接管。清单里的窗口要写 `"window": "small"`（留到用户处理）或 `"popup"`（切到别的窗口就收起）。

```ts
const island = cx.service(IslandV1)
cx.run(island.open_window({ window: 'ring' }), () => undefined, e => ({ error: String(e) }))
```

每个插件同时最多一扇，60 秒内最多 12 次，勿扰、全屏挡住岛或用户关掉打断开关时不开，这几种都报 `busy`。其他窗口种类报 `unsupported`。完整规则见 [Rust 指南的同一节](../GUIDE.md#后台开不抢焦点的小窗)。

#### 点 Mac 菜单栏项目打开弹窗

把下面的条目并进 [package.json](../examples/menu-item/node/package.json#L20-L37) 的 `fuyu.points` 和 `fuyu.commands`。保留已有条目。左键点「便签」，浮屿就打开默认弹窗 `note`。在 `view` 里按 `surface.point === points.Window` 和 `surface.id === 'note'` 画内容。窗内按钮交给 `act`。不用再调一次 `open_window`。

```json
{
  "fuyu": {
    "runtime": "node",
    "points": [{
      "kind": "plugin-window/v1", "id": "note", "window": "popup",
      "title": { "zh": "便签", "en": "Note" }
    }],
    "commands": [{
      "id": "open", "title": { "zh": "打开便签", "en": "Open note" },
      "view": "note", "mac_menu_anchor": "note",
      "mac_menu_item": {
        "title": { "zh": "便签", "en": "Note" },
        "tooltip": { "zh": "查看提醒", "en": "Show reminder" },
        "icon": "hash"
      }
    }]
  }
}
```

Rust 插件用同样的字段。[计数器的 Cargo.toml](../examples/menu-item/rust/Cargo.toml#L24-L44) 把两处 id 都换成了 `counter`。

```toml
[package.metadata.fuyu]
points = [{ kind = "plugin-window/v1", id = "counter", window = "popup", title = { zh = "计数", en = "Count" } }]

[[package.metadata.fuyu.commands]]
id = "open"
title = { zh = "打开计数器", en = "Open counter" }
view = "counter"
mac_menu_anchor = "counter"

[package.metadata.fuyu.commands.mac_menu_item]
title = { zh = "计数", en = "Count" }
tooltip = { zh = "查看次数", en = "Show count" }
icon = "hash"
```

在 Node 项目里用 `fuyu plugin check` 查字段。报错里有命令名和字段路径。菜单栏的回退提醒写到标准错误，不会让检查失败。用 `fuyu plugin docs plugin-window/v1` 或 `fuyu plugin docs island/v1` 看两份例子。

- **显示什么**。插件要支持 Mac。按命令顺序，每插件只显示第一条有效的 `mac_menu_item`。里面只写 `title`、`tooltip`、`icon`。必填的 `title.zh` 和 `title.en` 各 1 到 12 个字符，首尾空格也算。不能全空白或含控制字符。
- **提示和图标**。`tooltip` 可省，默认用命令标题。写时补齐 `zh` 和 `en` 字符串。去掉首尾空白后，空串或含控制字符就用短标题。最多显示 120 个字符。`icon` 可省，填内置名，如 `hash`。这里不读插件图片，找不到就只显示文字。
- **点哪里**。左键在同一项上按下、松开才触发。右键、Control 点击和换包前的旧点击都无效。快捷键、托盘和插件自行开窗拿不到这次坐标。
- **开哪一扇**。`view` 和 `mac_menu_anchor` 都放在命令上，填本插件所有接入点中唯一的默认 `popup` id。锚点用字符串，别填 `true` 或 `note#two`。`view_setting` 选到已有接入点时优先，否则看 `view`。没有锚点或目标不匹配时走普通命令。选中窗口就直接开关窗口，跳过 `command`。没选中窗口才调 `command`。
- **放在哪里**。只定位新建的默认实例。目标写了 `at`、`at_setting`、`x`、`y` 或 `edge` 中任一项就不用菜单栏定位。固定位置写一对 `x`、`y`。`edge` 只给贴边小窗用。用户钉住的位置优先。浮屿按松开时的项目矩形选屏。点副屏上的项目，弹窗也在副屏。拿不到有效矩形或找不到屏幕时，普通弹窗按鼠标定位。
- **再点一次**。已有窗口和隐藏后恢复的窗口不会挪到项目下方。再点通常收起，点穿时先恢复点击。菜单栏点击没有开窗回执。目标失效时可能直接忽略，其他拒绝由宿主记录并退回。别依赖插件收到失败通知。需要结果时，从用户操作里调上面的窗口服务，用 `cx.run` 接结果。

Windows 忽略 `mac_menu_item` 和 `mac_menu_anchor`，仍可用普通命令。`in_tray` 单独控制托盘菜单。菜单栏点击不需要绑定快捷键。要给命令加默认快捷键用 `key`，Mac 优先用 `mac_key`。用户自己设的键优先。

### 插件自己把组件放上桌面、拿下来

`fuyu.uses` 里写 `island/v1`，`points` 里声明 `widget/v2`。在按钮的 `act` 里调。

```ts
const island = cx.service(IslandV1)
cx.run(island.add_widget({ widget: 'cups' }), card => ({ added: card.instance }), e => ({ failed: String(e) }))
cx.run(island.list_widgets(), cards => ({ cards }), e => ({ failed: String(e) }))
cx.run(island.remove_widget({ instance: 'desktop/3' }), () => ({ removed: true }), e => ({ failed: String(e) }))
```

- 只看得到、动得了自己的组件。`instance` 和组件画面里的实例名是同一个。`configured` 为真表示卡上有改过的设置。
- 增加和移除要用户刚点过，否则回 `unsupported`。有设置的卡，移除前浮屿弹窗问用户，不同意回 `cancelled`。框里默认选「否」。调用超时后框自己收起，卡保持原样。
- 总开关关着时增加回 `not-ready`，满 48 张回 `too-large`，正在问用户时回 `busy`。首页卡片不归它管，没有变化事件。
- 测试里用 `host.serve(IslandV1, { list_widgets, add_widget, remove_widget })` 自己写假实现。

`island/v1` lets a plugin list, add and remove its own desktop cards. Adding and removing need a user press.

### 每张组件卡单独设置

清单的 `widget/v2` 上同时写 `settings = true` 和 `card_settings = true`，卡片菜单的「组件设置」就打开一个只管这一张卡的小窗，不再跳插件设置页。首页卡和桌面卡都一样。

小窗画的是 `point` 为 `points.Settings`、`id` 为组件 id、带实例号的那一块。`env.frame.widget` 是这张卡的配置和版本，保存照旧用 `cx.updateWidget`。

```ts
view(state, surface, env) {
  const widget = env.frame.widget
  if (surface.point === points.Settings && widget) {
    const city = String(widget.config.city ?? '')
    return view.input({ key: 'city', name: '城市', value: city, submit: view.action('city') })
  }
  return view.text('…')
},
act(state, event, cx) {
  const widget = cx.env.frame.widget
  if (event === 'city' && widget && typeof cx.value === 'string') {
    cx.updateWidget(widget.instance, widget.revision, { city: cx.value })
  }
}
```

- 配置一变小窗自动重画；卡被删掉、桌面组件关掉或插件被停用、换包时小窗自己关掉。
- 浮屿版本太旧时仍打开插件设置页。旧版开发包画不出这一页，加这个键前先升级。
- 测试用 `host.render(surface(points.Settings, 'cups', 'desktop/1'), { width: 388, height: 488, dark: false, widget })`，`widget.instance` 要和界面实例号一致。

Set `settings = true` and `card_settings = true` on a `widget/v2` point to give each card its own settings window. It renders `points.Settings` with the widget id and the card instance; `env.frame.widget` holds that card's config.

### 投递和回执

- 要把改好的文字拿回来：接收方给命令写 `answers: true`（可加 `max_chars`，超过这么多字就不列出），在 `command` 里叫一次 `cx.answer(字符串或 Promise)`，别给它配快捷键（别处按到时最多等 10 秒）。发起方先 `cx.service(IntentsV1).answering({ text })`，选中后 `call({ target, payload: { text } })`，拿到 `{ plugin, command, text }`。最多等 120 秒：超时回 `timeout`，对方停用或不见了回 `peer-gone` 等，没给结果回 `unsupported`。浮屿不替你粘贴。测试用 `bus.setAnswering([...])` 和 `await host.commandAnswer(name, { text })`。Windows 和 Mac 一样。
- 在 `fuyu.commands` 的命令里写 `accepts: ["text", "files", "image", "url"]`。只写支持的种类。发送方先调 `cx.service(IntentsV1).find({ kind, count })`。选中后把原样的 `target` 和 `payload` 传给 `dispatch`。一次查询只投一个目标。接收方用 `command(state, name, cx)` 读 `cx.value`。图片用 `cx.run(cx.blobs.read({ blob: cx.value.image }), onRead)` 读，不要释放借来的图片。
- 先订阅 `ServicesV1.events.changed`，再用 `cx.service(ServicesV1).resolve(names)` 取快照。只对 `ready` 开按钮。收到空名字列表、修订号跳过或 `eventsMissed` 时重新取全量。
- 横幅可以写 `expires_ms`（到期时间戳，最后两分钟岛里涨水）、`near_pointer: true`（用户刚动手的结果，出现在鼠标旁边）和 `window`（事情在哪个窗口里，`windows/v1` 的窗口编号，认不准就不写）。什么时候有用见 Rust 指南「横幅」。
- 横幅用 `cx.banner` 和 `cx.hideBanner`。在 `bannerDelivery(state, id, delivery, cx)` 读 `cx.deliveryRevision` 和 `queued`、`shown`、`unavailable`。关闭另走 `bannerClosed`。
- 发系统通知先订阅 `NotificationsV1.events.acted`。调用 `cx.service(NotificationsV1).show({ id, title, body, actions, replace })` 后，点击事件的 `seq` 等于回执的 `revision`。测试时从 `@fuyu-app/plugin/fake` 导入 `FakeBus`，在 `host.start()` 前调用 `new FakeBus(host)`。
- 锁屏时系统通知照常送达，回 `shown`，插件不用改。浮屿按系统锁屏设置遮住内容（Mac 一律遮住），拿掉按钮，确认解锁后静默换回；判断不出是否锁屏时按锁着处理。锁着时 `acted` 只收点正文。测试里设 `bus.locked = true`。
- 要三个按钮或配图用 `NotifyV1`（`fuyu.uses` 写 `notify/v1`）：先 `cx.watch(NotifyV1.events.pressed, null, ({ id, button }) => ({ id, button }))`，再 `cx.service(NotifyV1).show({ id, title, body, buttons: [{ id: 'copy', label: 'Copy' }], image, silent })`。点正文时 `button` 为 `null`。按钮至多三个；`image` 是 PNG、JPEG 或 GIF 的本机绝对路径，只在用户操作时能传，Mac 上限 8 MiB。Windows 和 Mac 都支持。
- `NotifyV1` 的点击在插件休眠时照样送到并叫醒它（订阅要写在启动时）；插件换过包后旧通知点了作废；浮屿退出前发的通知，重开后点了收不到。锁屏时照常送达，拿掉按钮，系统不让显示内容时连标题、正文和图一起换掉，解锁后静默换回。
- 假主程序里用 `host.serve(NotifyV1, { show: post => null })` 看发了什么，用 `host.emit(NotifyV1.events.pressed, { id: 'report', button: 'copy' })` 模拟点击。

### 键鼠空闲与锁屏睡眠

从 `@fuyu-app/plugin` 导入 `PowerV1`，在 `fuyu.uses` 写入 `power/v1`。`power.idle()` 返回 `{ seconds, millis }`（`seconds` 为 `number`，`millis` 为 `bigint`），只给键鼠空闲时长，不给按键内容。订阅 `PowerV1.states.idle` 传 `{ seconds }`（至少 `1` 秒，`0` 报 `bad-params`），先收到当前 `{ idle }`，之后只在跨过阈值和重新操作时各推一次；无人订阅时不轮询。

`power.lock_screen()`、`power.sleep()`、`power.display_off()` 分别锁屏、睡眠和关闭显示器。三项都必须在用户点击按钮或执行命令后的 10 秒内发起（`by_user`），后台自动调用报 `unsupported`。Windows 和 macOS 都支持；无交互桌面或机器不支持睡眠时报 `unsupported`。

```ts
const power = cx.service(PowerV1)
const off = cx.watch(PowerV1.states.idle, { seconds: 300 }, ({ idle }) => ({ away: idle }))
cx.onDispose(off)
cx.run(power.lock_screen(), () => undefined, err => ({ problem: String(err) }))
```

假主程序里用 `host.serve(PowerV1, { idle: () => ({ seconds: 15, millis: 15000n }), lock_screen: () => null })` 模拟调用，用 `host.emit(PowerV1.states.idle, { idle: true }, { seconds: 300 })` 推送空闲状态变化。

### 蓝牙外设电量与电池剩余时间

清单的 `uses` 里加 `"device/v1"`。`cx.service(DeviceV1).methods.peripherals()` 返回连着的蓝牙设备；订阅在连上、断开或电量变了时再来一次。只在有人订阅时才查（Windows 约 10 秒、macOS 约 30 秒一次）。

```ts
const off = cx.watch(DeviceV1.states.peripherals, null, list => ({ low: list.filter(one => (one.percent ?? 101) <= 20) }))
cx.onDispose(off)
```

每项是 `{ id, name, kind, percent, leftPercent, rightPercent, casePercent }`。`id` 在浮屿退出前不变；地址和序列号不给。读不到的电量是 `null` 或没有这一项，不要当成 0。左右耳和充电盒只有 macOS 分得出。用厂商自家接收器连的键鼠不在里面。

`SysinfoV1` 的 `battery` 另带 `remainingMinutes`、`timeToFullMinutes`、`rateMw`（放电为负）、`healthPercent`，系统不知道时为 `null` 或没有。假主程序用 `host.serve(DeviceV1, { peripherals: () => list })` 和 `host.emit(DeviceV1.states.peripherals, list)`。

### WebSocket 与局域网设备发现

从 `@fuyu-app/plugin` 导入 `LinksV1`、`LanV1`，按需把 `"links/v1"`、`"lan/v1"` 写入 `fuyu.uses`。

```ts
const links = cx.service(LinksV1)
cx.onDispose(cx.watch(LinksV1.events.happened, null, ev => ({ linkEvent: ev })))
cx.run(links.dial({
  name: 'ha',
  url: 'ws://192.168.1.10:8123/api/websocket',
  headers: [['Authorization', 'Bearer token']],
  protocols: ['ha.v1'],
  proxy: { type: 'direct' }
}), () => undefined)
```

- `dial` 支持自定义握手头 `headers`（不能覆盖 `Host`、`Upgrade`、`Connection`、`Sec-WebSocket-*`）、子协议 `protocols`（填了之后对方必须选中其中一个，否则连不上）和 `proxy`（默认 `{ type: 'user' }`，局域网设备直连用 `{ type: 'direct' }`，指定代理用 `{ type: 'url', url }`；本机回环始终直连）。
- 收到 `{ kind: 'dialed', link, name }` 并完成握手后，调用 `links.hold({ link, forMs: 0 })` 可把重连退避重置回 1 秒；停止重拨调用 `links.hang_up({ name: 'ha' })`。
- 发文字用 `links.send({ link, text })`，发二进制帧用 `links.send({ link, binary: new Uint8Array([1, 2]) })`（两者只填其一，单帧最多 512 KiB）。收到的文字是 `{ kind: 'message', link, text }`，二进制帧是 `{ kind: 'binary', link, data }`（`data` 为 `Uint8Array`）。`listen` 接进来的连接一样收发二进制帧；以前收到二进制帧会以 1003 断开，现在改为交给插件。
- 搜索局域网 mDNS 设备用 `cx.watch(LanV1.events.discovered, { service: '_hap._tcp' }, found => ({ found }))`，支持 `_服务._tcp`、`_服务._udp` 与 `_子类型._sub._服务._tcp`。`found` 含 `{ name, host, addresses, port, txt, gone }`，设备下线或过期时 `gone` 为 `true`；退订即停，不留常驻轮询。一个插件最多同时搜 16 种服务。假主程序测试用 `host.emit(LanV1.events.discovered, found, { service: '_hap._tcp' })`。
- **平台支持**：Windows 和 macOS 均支持 `links/v1` 与 `lan/v1`，没有不支持的平台（调试版未设 `FUYU_NEXT_LAN=1` 时 `lan/v1` 只走本机回环，正式版走局域网网卡）。

### 只许公网地址的网页请求

从 `@fuyu-app/plugin` 导入 `NetV1`，在 `fuyu.uses` 写入 `net/v1`。发请求时传 `publicOnly: true`（默认关闭），主程序会拒绝回环、内网、链路本地、保留段及本地域名（报 `protected`），初始地址、重定向每一跳及 DNS 解析出的每个地址都会检查，并直接连查过的地址。开启后跳过用户和系统代理；同时传 `{ type: 'url', url }` 代理报 `bad-params`。用户的代理软件把域名解析成假地址（`198.18.0.0/15`）时，只有 443 端口的 `https` 能通，靠证书认站点。Windows 和 macOS 都支持；依赖此保护的插件应在 `fuyu.min_fuyu` 写明最低主程序版本。测试用 `host.serve(NetV1, { request: ... })`。

```ts
import { NetV1 } from '@fuyu-app/plugin'

const parts: string[] = []
await cx.service(NetV1).methods.request(
  { url: 'https://example.com/', publicOnly: true, totalTimeoutMs: 10000 },
  { onPart: chunk => { if (chunk.type === 'text') parts.push(chunk.text) } }
)
```

### 连本机命名管道和域套接字

从 `@fuyu-app/plugin` 导入 `IpcV1`，在 `fuyu.uses` 写入 `ipc/v1`（只做客户端，不做监听）。Windows 传 `\\.\pipe\<名称>`（也可写 `//./pipe/<名称>`），macOS 传绝对路径的 Unix 域套接字（如 `/tmp/app.sock`），传当前系统不支持的地址类型报 `unsupported`。`sameUser` 默认 `true`（只连当前用户启动的服务，不属于同一用户报 `protected`），需要时显式传 `sameUser: false`。

```ts
import { IpcV1, type Context } from '@fuyu-app/plugin'

async function ping<A>(cx: Context<A>, address: string): Promise<Uint8Array> {
  const ipc = cx.service(IpcV1)
  const { id } = await ipc.open({ address, timeoutMs: 5_000 }, { signal: cx.signal })
  try {
    await ipc.write({ id, data: new TextEncoder().encode('ping\n') }, { signal: cx.signal })
    return (await ipc.read({ id, most: 4096, timeoutMs: 5_000 }, { signal: cx.signal })).data
  } finally {
    await ipc.close({ id })
  }
}
```

- 每个插件最多开 16 条，连接只在本次运行有效，插件停用、重载或崩溃时主程序自动关闭，挂起的读写报 `gone`。
- 单次内联写最多 1 MiB、读最多 256 KiB；大块数据用 `write_blob` / `read_blob`（单次最多 64 MiB）直接和 `blob/v1` 流式交换，不进插件内存。
- 测试用 `host.serve(IpcV1, { open, write, read, close })`；插件 `stop()` 时带 `signal: cx.signal` 的挂起调用会以 `cancelled` 中断。

### 别的程序的窗口、带文件打开和唤起

从 `@fuyu-app/plugin` 导入 `WindowsV1`、`AppsV1`，在 `fuyu.uses` 写入 `windows/v1`、`apps/v1`。下面三样只能在用户点按钮或执行命令后的 10 秒内调，要直接在 `act` 里发起；定时器和订阅回调里调回 `unsupported`。

```ts
const windows = cx.service(WindowsV1)
const apps = cx.service(AppsV1)
await windows.set_state({ id, state: 'minimized' })
await apps.launch({ path: program, files: [file] })
await apps.activate({ path: program })
```

- `set_state` 的 `id` 是 `windows.list(null)` 里的 `id`（`bigint`，放进按钮数据要先转成字符串）。`state` 是 `'minimized'`、`'maximized'` 或 `'restored'`，`restored` 同时取消最小化和最大化。浮屿自己的窗口回 `protected`，窗口没了回 `gone`，程序不让改或没有那个按钮回 `failed`。Mac 要「辅助功能」权限，没有回 `os-permission`；Mac 不支持 `maximized`。
- `launch` 的 `files` 是完整路径，最多 64 个，合计不超过 16 KiB。相对路径回 `bad-params`，文件不在回 `not-found`，这个程序收不了文件回 `unsupported`。不带 `files` 时和以前一样，后台也能调。
- `activate` 把运行中的程序带到最前面。只剩托盘或菜单栏图标的会再开一次让它亮出窗口，能多开的程序会因此多开一个。没在运行回 `gone`，认不出窗口（比如带启动参数的快捷方式）回 `unsupported`，没亮出窗口回 `failed`。
- 假主程序用 `host.serve(AppsV1, { activate: ({ path }) => null })` 接管。它不检查是不是用户点的，这一条要在真机上看。

### 鼠标热区和划词

从 `@fuyu-app/plugin` 导入 `PointerMonitorV1`、`SelectionV1`，在 `fuyu.uses` 写入要用的 `pointer-monitor/v1`、`selection/v1`：

```ts
const pointer = cx.service(PointerMonitorV1)
const offRegion = cx.watch(PointerMonitorV1.events.region, null, crossed => ({ crossed }))
cx.onDispose(offRegion)
cx.run(
  pointer.methods.set_regions({ regions: [{ id: 'top', x: 760, y: 0, width: 400, height: 4, enterDelayMs: 200 }] }),
  () => ({ watching: true }),
  err => ({ problem: String(err) })
)
const offPicked = cx.watch(SelectionV1.events.picked, null, picked => ({ picked }))
cx.onDispose(offPicked)
```

- `region` 来 `{ id, entered, x, y, leftDown }`，进一次、出一次。`set_regions` 整批替换，空数组是清掉；最多 32 个，`id` 不能重复，宽高大于 0，否则报 `bad-params`。
- `PointerMonitorV1.events.moved` 传 `{ throttleMs }`（25 到 2000，`0` 是 25），来 `{ x, y, leftDown }`。
- `picked` 来 `{ selection, at: { x, y, bounds }, app }`。拖选、双击或三击选中文字后触发。只靠辅助功能读，不碰剪贴板；读不出选区的程序、密码框、密码管理器和浮屿自己的窗口不来（macOS 上浮屿不抢焦点的窗口不一定认得出）。macOS 要先给浮屿辅助功能权限。拖窗口时程序里留着旧选区且不给外框，可能多来一次。
- 坐标单位和 `windows/v1` 的 `Bounds` 相同：Windows 是物理像素，macOS 是点。锁屏时、鼠标在全屏盖住的屏幕上时不算进热区，`moved` 也不来。没有订阅时不读鼠标。
- Windows 和 macOS 都支持。

假主程序里用 `host.serve(PointerMonitorV1, { set_regions: () => null })` 模拟调用，用 `host.emit(PointerMonitorV1.events.region, { id: 'top', entered: true, x: 800, y: 0, leftDown: false })` 推事件。

### 启动外部程序

从 `@fuyu-app/plugin` 导入 `ProcessV1`，在 `fuyu.uses` 写入 `process/v1`。在 `start`、`act` 等同步回调里用 `cx.run` 接结果。不要给这些回调、`stop` 或 `cx.onDispose` 的清理函数加 `async`。宿主不会等异步清理结束。

下面的例子在动作类型为 `string` 的插件里启动常驻程序。`program` 换成程序的完整路径。

```ts
const processes = cx.service(ProcessV1)
cx.run(processes.keep({ id: 'worker', program }), job => String(job.pid), err => String(err))
```

单次任务用 `processes.run({ program, args: [] })`。常驻程序会跨休眠、插件重启和更新保留。主程序在插件停用或自己退出时清理。要提前结束，调用 `processes.let_go({ id: 'worker' })`。接口见 `sdk/system/machine/src/process.rs`。

要持续往常驻程序写标准输入，或按原始字节块收输出（Windows 和 macOS 都支持），启动时传 `keepStdin: true` 和 `outputMode: 'chunks'`：

```ts
const encoder = new TextEncoder()
const kept = await processes.keep({ id: 'ssh', program: 'ssh', args: ['host', 'sh -s'], keepStdin: true, outputMode: 'chunks' })
await processes.write_stdin({ id: 'ssh', run: kept.run, data: encoder.encode('echo ok\n') })
await processes.close_stdin({ id: 'ssh' })
```

- `outputMode` 默认 `'lines'`，事件 `ProcessV1.events.said` 填 `line`；设为 `'chunks'` 时不等换行、不解码，原始字节放在 `said.bytes`（`Uint8Array`，单块最多 8 KiB，`line` 为空串），结束那一条 `said.ended` 非空。
- `write_stdin` 单次最多 1 MiB，多次调用按先后写，排队超过 16 个报 `busy`；`close_stdin` 等排在前面的写完再关。传入 `run: kept.run` 可防止写进同名重启后的新进程；未开 `keepStdin` 报 `bad-params`，程序已退出或已调 `close_stdin` 报 `gone`。
- `processes.info({ pid })` 返回的 `args` 会把令牌、密钥、密码值遮成 `***`，`--csrf_token` 这类令牌也遮。名字像、其实不是的保留原值：`--max-tokens 4096` 这类纯数字的上限，`--key-file /路径`，`--hotkey`、`--keymap`。

### 查看本机监听端口

从 `@fuyu-app/plugin` 导入 `SocketsV1`，在 `fuyu.uses` 写入 `sockets/v1`：

```ts
const sockets = cx.service(SocketsV1)
const endpoints = await sockets.listening_of(pid)
const loopback = endpoints.filter(e => e.address === '127.0.0.1' || e.address === '0.0.0.0' || e.address === '::1' || e.address === '::')
```

- `listening_of(pid)` 返回 `{ address: string; port: number }[]`（含 IPv4 和 IPv6，已排序去重）。Windows 和 macOS 都支持；进程不存在、没监听 TCP 端口，或 macOS 上属于其他用户时返回空数组。
- `listeners(port)` 按 IPv4 端口反查 `{ pid, address }[]`，只在 Windows 支持，macOS 报 `unsupported`。

Node 插件共用一个进程。停用或崩溃只结束当前 Worker 时，直接用 `node:child_process` 启动的程序可能还在运行。长期任务请交给主程序。文件路径用 `cx.env.dataDir` 或 `import.meta.url` 拼出绝对路径，不依赖当前工作目录。

`memory_mb` 限制每个 Worker 的 V8 老生代。Buffer 等外部内存仍占用整个进程的内存。进程耗尽内存或被回收时，同进程的其他 Node 插件也会中断。读大文件要分块，限制同时处理的份数。内联字节和 blob 都受 `cx.blobs.read` 的 `limit` 和 `signal` 约束。

### 打字、按键和向指定窗口粘贴

从 `@fuyu-app/plugin` 导入 `KeyboardV1`、`PasteV1`，在 `fuyu.uses` 写入 `keyboard/v1`、`paste/v1`。`type_text`、`key_tap`、`paste_to`、`send_key` 都要用户刚点了按钮或触发了命令（`by_user`），定时器或订阅里直接调会报 `unsupported`。

```ts
const keyboard = cx.service(KeyboardV1)
cx.run(keyboard.type_text({ text: '直接敲字，不占剪贴板', enter: true }), () => 'typed', err => String(err))
cx.run(keyboard.key_tap({ key: 'k', modifiers: ['meta'] }), () => 'tapped', err => String(err))

const paste = cx.service(PasteV1)
const ask = { window: windowId, text: '继续刚才的任务', submit: 'command-enter' as const }
cx.run(paste.paste_to(ask), outcome => outcome, err => String(err))
cx.run(paste.send_key({ window: windowId }), outcome => outcome, err => String(err))
```

- `type_text` 限 1 到 2000 个字符，`\n` 和 `\r\n` 按回车，`\t` 按 Tab，不改剪贴板。目标框禁止粘贴时（终端、远程桌面、虚拟机）用它。
- `window` 填 `WindowsV1` 返回的窗口编号（`bigint`）。`preserveClipboard` 默认 `true`：先存下原剪贴板，临时写入不进剪贴板历史，贴完还原。`submit` 是 `'none'`、`'enter'` 或 `'command-enter'`，最后一种在 Windows 发 `Ctrl+Enter`，在 Mac 发 `Command+Enter`。`send_key` 现在只发 `Escape`。
- `KeyboardV1` 用错误说明原因：密码框和管理员窗口是 `protected`，锁屏或焦点切走是 `gone`。`PasteV1` 用返回值：`'sent'`、`'elevated'`、`'unpermitted'`、`'no-target'`、`'protected'`、`'unsaved'`。
- `paste.paste({ enter: false })` 把键盘交回刚才的窗口再发粘贴快捷键（先用 `ClipboardV1` 写好内容）。弹窗、岛页、侧翼、托盘卡、桌面卡里点按钮都能用；插件没开弹窗时要用户刚点过或触发过命令（`by_user`）。原窗口关了或键盘没回去，返回 `'no-target'`，不会贴进别的程序。Mac 上按程序认原窗口，同一程序里换了窗口认不出。
- 浮屿不监听用户在别的程序里按的键。做顺序粘贴队列时，收到 `'sent'` 再推进下一条。
- Mac 要「辅助功能」权限，缺少时 `KeyboardV1` 报 `os-permission`，`PasteV1` 返回 `'unpermitted'`。Mac 没有 `Insert`、`PrintScreen`、`Pause` 和 `F21`–`F24`，按这些键报 `unsupported`。

### 列出和切换音频输出设备

从 `@fuyu-app/plugin` 导入 `AudioV1`，在 `fuyu.uses` 写入 `audio/v1`。单次读取调 `cx.service(AudioV1).outputs()`，跟进耳机插拔和系统默认设备变化用 `cx.watch(AudioV1.states.outputs, null, list => …)`（退订后主程序自动停掉底层监听）。每项是 `{ id, name, kind, isDefault }`，当前默认输出排在最前；`kind` 为 `'speaker' | 'headphones' | 'headset' | 'bluetooth' | 'monitor' | 'usb' | 'other'`。

```ts
import { AudioV1, definePlugin, view, type System } from '@fuyu-app/plugin'

type Output = System.SoundAudioOutput
type Act = { outputs: Output[] } | { pick: string } | { failed: string }

export default definePlugin<{ outputs: Output[]; problem: string }, Act>({
  initial: () => ({ outputs: [], problem: '' }),
  start(_, cx) {
    cx.onDispose(cx.watch(AudioV1.states.outputs, null, outputs => ({ outputs })))
  },
  view: state => view.column(state.outputs.map(item =>
    view.button(item.isDefault ? `● ${item.name}` : item.name, { pick: item.id })
  )),
  act(state, act, cx) {
    if ('outputs' in act) { state.outputs = act.outputs; state.problem = ''; return }
    if ('failed' in act) { state.problem = act.failed; return }
    cx.run(cx.service(AudioV1).set_output({ id: act.pick }), () => undefined,
      e => ({ failed: e instanceof Error && 'code' in e ? String(e.code) : 'failed' }))
  }
})
```

- **必须在用户动作里切换**。`set_output({ id })` 只能由按钮点击等 10 秒内的用户操作触发（`by_user`），后台定时或事件回调直接调用会收到 `unsupported`。
- **平台支持与错误码**。Windows 和 macOS 都支持列举、监听插拔与外部切换及改默认输出；系统不允许切换时回 `unsupported`，设备已断开或 `id` 不存在回 `not-found`，空 `id` 回 `bad-params`。其他平台没有桌面宿主实现，调用回 `unsupported`。
- **假主程序测试**。用 `host.serve(AudioV1, { outputs: () => list, set_output: ({ id }) => { … } })` 接管调用，用 `host.emit(AudioV1.states.outputs, list)` 推送插拔或外部切换后的新列表。

### 录麦克风声音

从 `@fuyu-app/plugin` 导入 `AudioRecordV1` 和 `BlobV1`，在 `fuyu.uses` 写入 `audio-record/v1`、`blob/v1`。录出来的是 16 kHz 单声道 16 位 PCM WAV，音频数据留在主程序临时文件里，停录后只返回 `blob` 句柄（默认最长 5 分钟，可在 `start({ maxSeconds })` 设 1 到 1800 秒，每插件同时最多 1 路）。

```ts
import { AudioRecordV1, BlobV1, definePlugin, view, type System } from '@fuyu-app/plugin'

type Act =
  | { started: bigint }
  | { level: System.SoundRecordLevel | null }
  | { done: System.SoundRecordRecorded | null }
  | { saved: string }
  | { toggle: true }
  | { failed: string }

export default definePlugin<{ id: bigint | null; doneId: bigint | null; level: number; path: string; problem: string }, Act>({
  initial: () => ({ id: null, doneId: null, level: 0, path: '', problem: '' }),
  start(_, cx) {
    cx.onDispose(cx.watch(AudioRecordV1.states.level, null, level => ({ level })))
    cx.onDispose(cx.watch(AudioRecordV1.events.ended, null, ended => ({ done: ended.recorded ?? null })))
  },
  view: s => view.button(s.id !== null ? `停止 (${Math.round(s.level * 100)}%)` : '开始录音', { toggle: true }),
  act(s, act, cx) {
    if ('level' in act) { s.level = act.level?.level ?? 0; return }
    if ('started' in act) { s.id = act.started; s.problem = ''; return }
    if ('saved' in act) { s.path = act.saved; return }
    if ('failed' in act) { s.problem = act.failed; return }
    const err = (e: unknown) => ({ failed: e instanceof Error && 'code' in e ? String(e.code) : 'failed' })
    if ('done' in act) {
      s.id = null
      const rec = act.done
      if (!rec || s.doneId === rec.id) return
      s.doneId = rec.id
      cx.run(
        cx.blobs.withOwned([rec.blob], () => cx.service(BlobV1).save({ id: rec.blob, path: 'clip.wav' })),
        saved => ({ saved: saved.path }),
        err
      )
      return
    }
    const rec = cx.service(AudioRecordV1)
    if (s.id === null) cx.run(rec.start({}), r => ({ started: r.id }), err)
    else cx.run(rec.stop({ id: s.id }), r => ({ done: r }), err)
  }
})
```

- **取消与收尾**。放弃当前录音调 `rec.cancel({ id })`（不建 blob，返回是否命中）。达到时长上限（`'max-duration'`）、电脑睡眠（`'sleep'`）或默认麦克风断开无法重连（`'device-lost'`）时主程序自动把已录内容封成 WAV，通过 `AudioRecordV1.events.ended` 推送；中途停用插件会立即停止采集并释放临时音频。
- **权限与错误码**。系统未授麦克风权限时失败对象满足 `err.code === 'os-permission'` 且 `err.permission === 'microphone'`；无麦克风回 `not-found`，已在录音回 `busy`，时长越界回 `bad-params`，不支持回 `unsupported`。可在用户操作后配合 `OsPermissionV1`（`os-permission/v1`）查权限状态或打开系统设置页：

```ts
const perm = cx.service(OsPermissionV1)
const state = await perm.state({ name: 'microphone' })
if (state === 'missing') await perm.open_settings({ name: 'microphone' })
```

`OsPermissionV1` 识别的名字：`accessibility`、`screen-recording`、`automation`、`pasteboard`、`notifications`、`keychain`、`files-and-folders`、`microphone`；返回 `'granted' | 'missing' | 'not-needed' | 'unknown'`，查询绝不弹框（Windows 各项均返回 `'not-needed'`，仅 `'notifications'` 支持 `open_settings`）。
- **假主程序测试**。用 `host.serve(AudioRecordV1, { start: …, stop: …, cancel: … })` 接管调用，用 `host.emit(AudioRecordV1.states.level, { id: 1n, level: 0.4, peak: 0.7, elapsedMs: 500n })` 和 `host.emit(AudioRecordV1.events.ended, …)` 模拟音量和自动收尾。

### 单个窗口截图和识别语言

`fuyu.uses` 按需写 `screen/v1`、`screen-pick/v1`、`ocr/v1`。

```ts
const screen = cx.service(ScreenV1)
await screen.capture({ source: { window: id }, to: path, windowShadow: false })
await cx.service(ScreenPickV1).open({ isolateWindow: true })
const { installed, addable } = await cx.service(OcrV1).languages(null)
if (!installed.length && addable) await cx.service(OcrV1).open_language_settings(null)
```

- `capture` 的 `window` 来源只截那一个窗口；不许被截屏的窗口回 `failed`，Mac 没有录屏权限回 `os-permission`。`windowShadow` 只有 macOS 支持，Windows 回 `unsupported`。
- `isolateWindow` 让框选时点中的单个窗口不带遮挡。回来的 `shot.isolated` 说明有没有做到：画过东西、抓不到或窗口跨出屏幕时没有。
- `installed` 为空时认字回 `unsupported`。`open_language_settings` 只有 Windows 支持，macOS 回 `unsupported`。
- Windows 上带 `Shift` 的数字快捷键按小键盘数字也会触发。
- 假主程序用 `host.serve(OcrV1, { languages: () => ({ installed: [], addable: true }), open_language_settings: () => null })` 接管。

### 录屏

从 `@fuyu-app/plugin` 导入 `ScreenRecordV1` 和 `BlobV1`，在 `fuyu.uses` 写入 `screen-record/v1`、`blob/v1`。把屏幕区域（`{ region: { x, y, width, height } }`，Windows 为物理像素、macOS 为逻辑点）或单个窗口（`{ window: id }`）录成 H.264 MP4，可选 `systemAudio: true` 附带系统声音。画面全程不进插件内存，边录边刷分片 MP4（主程序异常退出时已落盘部分也能打开），停录后返回 `blob` 句柄。每插件同时最多 1 路，帧率 1–60（默认 30），有效时长默认 600 秒、上限 1800 秒，单文件上限 480 MiB（在单插件 `blob/v1` 512 MiB 配额之内）。

```ts
import { BlobV1, ScreenRecordV1, definePlugin, view, type System } from '@fuyu-app/plugin'

type Act =
  | { started: bigint }
  | { progress: System.CaptureRecordProgress | null }
  | { done: System.CaptureRecordRecorded | null }
  | { saved: string }
  | { toggle: true }
  | { pause: boolean }
  | { failed: string }

export default definePlugin<{ id: bigint | null; doneId: bigint | null; ms: bigint; paused: boolean; path: string; problem: string }, Act>({
  initial: () => ({ id: null, doneId: null, ms: 0n, paused: false, path: '', problem: '' }),
  start(_, cx) {
    cx.onDispose(cx.watch(ScreenRecordV1.states.progress, null, progress => ({ progress })))
    cx.onDispose(cx.watch(ScreenRecordV1.events.ended, null, ended => ({ done: ended.recorded ?? null })))
  },
  view: s => view.row([
    view.button(s.id !== null ? `停止 (${s.ms / 1000n}s)` : '开始录屏', { toggle: true }),
    ...(s.id !== null ? [view.button(s.paused ? '继续' : '暂停', { pause: !s.paused })] : [])
  ]),
  act(s, act, cx) {
    if ('progress' in act) { s.ms = act.progress?.elapsedMs ?? 0n; s.paused = act.progress?.paused ?? false; return }
    if ('started' in act) { s.id = act.started; s.problem = ''; return }
    if ('saved' in act) { s.path = act.saved; return }
    if ('failed' in act) { s.problem = act.failed; return }
    const err = (e: unknown) => ({ failed: e instanceof Error && 'code' in e ? String(e.code) : 'failed' })
    const rec = cx.service(ScreenRecordV1)
    if ('pause' in act && s.id !== null) { cx.run(rec.pause({ id: s.id, paused: act.pause }), p => ({ progress: p }), err); return }
    if ('done' in act) {
      s.id = null; s.paused = false
      const item = act.done
      if (!item || s.doneId === item.id) return
      s.doneId = item.id
      cx.run(
        cx.blobs.withOwned([item.blob], () => cx.service(BlobV1).save({ id: item.blob, path: 'screen.mp4' })),
        saved => ({ saved: saved.path }),
        err
      )
      return
    }
    if (s.id === null) {
      cx.run(rec.start({ target: { region: { x: 0, y: 0, width: 1280, height: 720 } }, systemAudio: true }), r => ({ started: r.id }), err)
    } else {
      cx.run(rec.stop({ id: s.id }), r => ({ done: r }), err)
    }
  }
})
```

- **取消与自动收尾**。放弃录制调 `rec.cancel({ id })`（删除临时 MP4，不建 blob）。达到时长或 480 MiB 大小上限（`'max-duration'` / `'max-size'`）、磁盘空间不足（`'disk-full'`）、睡眠（`'sleep'`）或目标窗口/显示器丢失（`'target-lost'`）时自动封尾并通过 `ScreenRecordV1.events.ended` 推送；插件停用时立即停止采集并清理临时文件。
- **权限与错误码**。macOS 未授屏幕录制权限时 `err.code === 'os-permission'` 且 `err.permission === 'screen-recording'`；系统不支持录屏或请求了 `systemAudio: true` 但不支持系统声音回 `unsupported`，已在录回 `busy`。
- **假主程序测试**。用 `host.serve(ScreenRecordV1, { start: …, pause: …, stop: …, cancel: … })` 接管调用，用 `host.emit(ScreenRecordV1.states.progress, { id: 1n, elapsedMs: 2000n, paused: false })` 和 `host.emit(ScreenRecordV1.events.ended, …)` 模拟进度与自动收尾。

### 放声音和 Windows N / KN 版

到点提醒用 `TimerV1`，在 `fuyu.uses` 写入 `timer/v1`。下面这条提醒一分钟后响。它循环播放，20 秒内从静音连续升到原音量的 35%。下一遍接着升，不动设备总音量。

```ts
await cx.service(TimerV1).after({
  id: 'tea', millis: 60000n,
  notice: { title: '茶泡好了', sound: 'complete', volume: 0.35, fadeInMs: 20000, repeat: 0 }
})
```

不填 `sound` 就不播放。省略 `volume` 用原音量，写 0 静音。只传 0 到 1 的有限数，不传 `null`。`fadeInMs` 是非负整数毫秒，省略或写 0 就直接按目标音量播放。`repeat` 写 1 响一遍，写 0 循环到提醒结束，最多 5 分钟。

直接用 `cx.service(AudioV1).play(…)` 播放时，也能传 `volume` 和 `fadeInMs`，循环用 `looping: true`。

Windows N / KN 版没装「媒体功能包」时，`AudioV1` 的 `play` 只能放 PCM 的 WAV（浮屿自带提示音就是这种）；放 mp3 这类别的格式回 `unsupported`。要在所有机器上都响，音频文件用 16 位 PCM 的 WAV。

### 本机小服务和网页钩子

从 `@fuyu-app/plugin` 导入 `HttpServerV1`，在 `fuyu.uses` 写入 `http-server/v1`。服务只监听本机 `127.0.0.1`，始终拒绝带 `Origin` 或 `Host` 不匹配的请求（回 `403`），并且不能关掉口令校验。Windows 和 macOS 均支持。

```ts
const http = cx.service(HttpServerV1)
cx.onDispose(cx.watch(HttpServerV1.events.request, null, req => ({ req })))
cx.run(http.mount({
  path: '/hooks',
  fallback: { status: 504 },
  auth: { type: 'hmac', header: 'x-hub-signature-256', secret, prefix: 'sha256=' }
}), mounted => ({ url: mounted.url }), err => ({ error: err.code }))
```

- **口令写法**。省略 `auth`（或 `{ type: 'session' }`）时由主程序生成会话 `Bearer` 令牌。自定义口令或密钥至少 16 字节，过短、空白或使用 `Host`、`Content-Type` 等常规头会报 `bad-params`：
  - `{ type: 'bearer', token }`：验 `Authorization: Bearer <token>`。
  - `{ type: 'header', name: 'x-webhook-token', token, prefix? }`：验自定义请求头，转发给插件时剥掉该头。
  - `{ type: 'path', token }`：验挂载路径后紧跟的 `/<token>` 段，`mounted.url` 已包含 `/<token>`，`req.path` 已去掉该段。
  - `{ type: 'hmac', header, secret, prefix?, encoding?, parts? }`：验 HMAC-SHA-256 签名。`encoding` 默认 `'hex'`，可设 `'base64'`；`parts` 省略时签原始请求体，填写时可组合 `{ type: 'text', text }`、`{ type: 'header', name }`、`{ type: 'method' }`、`{ type: 'path' }`、`{ type: 'query' }`、`{ type: 'body' }`、`{ type: 'bodySha256' }`（必须含 `body` 或 `bodySha256`）。`mounted.token` 为空串。
- **应答与恢复**。启动时调 `await http.pending()` 接回仍在等待的请求（大列表由 SDK 自动合并分段），收到请求后调 `await http.respond({ id: req.id, response: { status: 200 } })`。对端提前断开会收到 `HttpServerV1.events.gone`。测试用 `host.serve(HttpServerV1, { mount, respond, pending })` 与 `host.emit(HttpServerV1.events.request, req)` 模拟。

### 弹出外部磁盘

`volumes/v1` 写进 `fuyu.uses`。`external()` 列出插着的 U 盘、存储卡和 USB 硬盘，`eject({ root })` 安全弹出一个，返回成功就能拔了。

```ts
const volumes = cx.service(VolumesV1)
cx.run(volumes.eject({ root: volume.root }), () => ({ ejected: volume.root }), err => ({ failed: err.code }))
```

只能在用户动作里调，否则回 `unsupported`。还有程序占着回 `busy`，系统盘和内置盘回 `protected`，那里没有盘回 `not-found`。Windows 和 macOS 都支持。测试用 `host.serve(VolumesV1, { external: () => list, eject: ({ root }) => { … } })`。

`eject` removes an external drive safely and only works from a user action. It fails with `busy`, `protected` for the system or an internal drive, or `not-found`.

### 复制和跨盘搬移文件

`fs/v1` 写进 `fuyu.uses`。`transfer` 复制文件或文件夹，`deleteSource: true` 是搬移，可以跨盘。进度走 `onPart`，字节数是 `bigint`。

```ts
const fs = cx.service(FsV1)
const stop = new AbortController()
await fs.methods.transfer(
  { from, to, deleteSource: true },
  { signal: stop.signal, onPart: p => report(p.phase, p.bytes ?? 0n, p.ofBytes ?? 0n) }
)
```

`to` 处已经有东西就回 `bad-params`，从不覆盖。跨盘时先拷、逐字节核对、改名到位，搬移到这时才删原文件；失败或取消时原文件原样留着。`phase` 是 `'copying' | 'checking' | 'removing' | 'done'`。原文件中途变了、或者有删不掉的回 `busy`。链接不复制。最多 10 万项、同时 4 个、一次 4 小时。细节同 Rust 指南的“复制和跨盘搬移文件”。测试用 `host.serve(FsV1, { transfer: (input, cx) => cx.part({ phase: 'done' }) })`。

`transfer` never overwrites `to`. Across drives it copies, compares, renames into place and only then removes the source of a move.

### 从上次的位置读大日志

`ScanV1` 的 `stream_lines` 读完整个文件，下次从上次停下的地方继续；`lines` 只看开头 4 MiB。在 `fuyu.uses` 写入 `scan/v1`。Windows 和 macOS 都支持。偏移是 `bigint`。

```ts
const scan = cx.service(ScanV1)
async function added(saved: Record<string, bigint>) {
  const found: string[] = []
  let offsets = saved
  await scan.methods.stream_lines(
    { files: ['/logs/agent.jsonl'], offsets: saved, zstd: true },
    { onPart: page => {
      for (const hit of page.found ?? []) found.push(hit.line.text ?? '')
      if (page.offsets) offsets = page.offsets
    } }
  )
  return { found, offsets }
}
```

调用成功后才保存 `offsets`、采用 `found`；失败时都丢掉。最后一段的 `more` 为真就带着新偏移再调一次。`restarted` 里是变短、已从头重读的文件序号，之前攒的数要丢掉。`per_file` 限制每个文件一次给几条。`zstd` 解开 `.zst`，偏移按解开后的字节算。还在写的日志不要开 `unfinished`。测试用 `host.serve(ScanV1, { stream_lines: (input, cx) => cx.part(page) })`。

Use `stream_lines` to read whole files and resume later; `lines` stops after 4 MiB. Keep the new offsets and the matches only when the call succeeds. Call again while `more` is true. Forget old totals for files listed in `restarted`.

`db.open` 的只读方式不会在别的程序的库旁边建文件。有 `-wal` 内容却没有 `-shm` 的库打不开。 / A read-only `db.open` makes no file beside another program's database. A database with a non-empty `-wal` and no `-shm` is refused.

### 简体转繁体

从 `@fuyu-app/plugin` 导入 `TextV1`，在 `fuyu.uses` 写入 `text/v1`。`to_traditional({ texts })` 按常用词组将简体转为繁体（如 `头发`→`頭髮`、`发现`→`發現`、`干净`→`乾淨`、`干活`→`幹活`），`simplify({ texts })` 是反方向。一次最多 500 段（超限报 `bad-params`），顺序和字数不变，含日文假名的整行原样保留。Windows 和 macOS 结果一致；旧主程序没有这个方法时报 `unsupported` 或 `no-method`。测试用 `host.serve(TextV1, { to_traditional: ({ texts }) => ... })`。

```ts
import { TextV1 } from '@fuyu-app/plugin'

const traditional = await cx.service(TextV1).to_traditional({ texts: ['头发', '发现'] })
```

### 侧翼快捷按钮 / Side wing buttons

```js
cx.wingAction('timer', { name: 'Pause', icon: 'pause', command: 'toggle', tone: 'good', active: true })
cx.removeWingAction('timer')
```

用清单里的 `id` 是改那个按钮（空字段照清单，`hidden: true` 收起它）；新的 `id` 是新增，要填 `name` 和清单里声明过的 `command`。每个插件最多 4 个，重启后要重新放。命令收到 `{ edge: 'left' | 'right', id }`。按着时按钮被换掉或撤掉，松手不触发。假宿主用 `host.wingAction(id)` 和 `host.pressWing(id, 'left')`。Windows 和 Mac 一样，Mac 版还没在真机上看过。

Use a manifest `id` to change that button (empty fields keep the manifest values, `hidden: true` removes it), or a new `id` to add one, which needs `name` and a `command` declared in the manifest. At most 4 ids per plugin; put them again after a restart. The command receives `{ edge, id }`. A button replaced or removed while held does nothing on release. Same on Windows and macOS; macOS is not verified on real hardware.

### 收起条正中和引导步骤 / Centre of the closed bar and setup steps

在 `package.json` 的 `fuyu.points` 里声明，内容都由 `view` 画。 / Declare them under `fuyu.points` in `package.json`; `view` draws both.

```json
{
  "fuyu": {
    "points": [
      { "kind": "island.center/v2", "id": "center", "title": { "zh": "读数", "en": "Count" } },
      { "kind": "onboarding.step/v1", "id": "setup", "title": { "zh": "连接账号", "en": "Connect" } }
    ]
  }
}
```

```js
view(state, surface) {
  if (surface.point === points.Center) return view.text(String(state.count))
  if (surface.point === points.Onboarding) return view.button('连接', { connect: true })
  return view.text('')
}
```

- 正中：每个插件 1 个，几个插件都声明时只取排在最前的一个。最高 26，宽过 200 的裁掉。放不下或岛竖着贴边时不显示，也不会挤掉用户的收起条项目。
- 引导步骤：每个插件 2 步。内置引导走完后在首页逐张出现，点过“下一步 / 完成”就记住。没有单独的完成回调，离开屏幕时 `visible` 收到 `false`。
- Windows 和 Mac 一样，Mac 版还没在真机上看过。假宿主用 `host.render({ point: points.Center, id: 'center' })`。

The centre takes one plugin, the first that declares it; at most 26 high and 200 wide, and it gives way when the bar is full or docked at a side without displacing bar items. Setup steps (two per plugin) appear on Home after the built-in guide; the host owns the Next / Done button and there is no completion callback beyond `visible` turning `false`. Same on Windows and macOS; macOS is not verified on real hardware.

## 4. 测试和打包 / Test and bundle

在项目里保存 `test/counter.test.mjs`。Node 22.12 开发机先执行 `fuyu plugin build`，再执行 `node --test`。假主程序也能直接接收用 ESM 写的插件。异步回调可用 `await host.settle()` 等当前事件循环的工作结束。文件读写等外部任务要等它们自己的完成信号。

Save the following as `test/counter.test.mjs`. Run `fuyu plugin build` and then `node --test`. The fake also accepts an ESM definition directly. Use `await host.settle()` for queued continuations. Wait for explicit completion when testing external I/O.

```js
import test from 'node:test'
import assert from 'node:assert/strict'
import { page } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import counter from '../target/fuyu/counter/plugin.mjs'

test('count', () => {
  const host = fake(counter).locale('en').start()
  host.show(page())
  host.click(page(), 'Clicks: 0')
  assert.deepEqual(host.stop(), { count: 1 })
})
```

`fuyu plugin check` 读取清单、对照文案、检查类型，并在内存里试打包。开发机用 Node 22.12 以上。若写 `engines.node`，范围要包含打包工具核对的 26.13.1。`fuyu plugin build` 输出目录，内有 `plugin.toml`、`plugin.mjs`、`assets/`、`THIRD_PARTY_NOTICES` 和可选说明。入口上限 5 MiB。工具把 SDK 和纯 JS 依赖一起打包，外部导入只留 Node 内置模块。

`check` validates metadata, translations and types and tries an in-memory bundle. Use Node 22.12 or newer. If specified, `engines.node` must include the bundler baseline of 26.13.1. `build` writes a directory containing `plugin.toml`, `plugin.mjs` (up to 5 MiB), `assets/`, `THIRD_PARTY_NOTICES` and optional documents. The SDK and JS dependencies ship inside the entry. Only Node built-ins remain external.

### 在主程序里调试

`fuyu plugin dev` 监听改动并重编。用 `--app` 或 `FUYU_APP` 指向主程序，没指定时只重编。装好的 Fuyu Next 要先在「设置 → 更多 → 开发者」打开「开发者模式」。安全模式下不会加载开发包。

主程序的 Worker 会调用默认导出的 `createRuntime`，优先用 `turnJson` 处理消息。上面的模拟宿主可以测插件逻辑。开窗、点穿和多屏位置要在主程序里确认。

开发机能打包，主程序仍可能提示「要先下载 Node」。首次加载开发包时，没查到这条路径会自动准备 Node。主程序成功接入市场的运行环境后，会用市场管理并校验的 Node，此时设置 `FUYU_NODE_PATH` 不会覆盖它。

## 5. SDK 的宿主接口 / SDK host API

从 `plugin.mjs` 取默认导出。每个 Worker 调用一次 `definition.createRuntime({ push, diagnostic })`。异步 `push(batch)` 用入口或运行时导出的 `stringifyWire(batch)` 编码。队列满时抛出带 `code: "busy"` 的错误，开发包会暂存并重试。关闭实例时调用 `runtime.dispose()`。

宿主把原始 UTF-8 JSON 文本和消息条数传给 `runtime.turnJson(text, piece, count)`。`piece(text)` 依次收到前面的批次，返回值是最后一批，空批返回 `[]`。保留原文，普通 JSON 解析会丢失大整数精度和旧版小数的写法。

需要传对象时，用入口导出的 `parseWire(text)` 读取消息，交给 `runtime.turn(batch)`，再用 `stringifyWire(batch)` 编码结果。已有调用方仍可用 `definition.turn(batch, push)`。同一份默认导出会复用第一次调用创建的实例。对象里的大整数用 `bigint`，传输时写成十进制 JSON 数字。SQLite 浮点数带标记，例如 `{"f":"1e0"}`。SDK 负责转换，插件代码仍用 `number`。

Import the default definition from `plugin.mjs`. Create one runtime per instance. Pass original JSON text to `turnJson`. Send any earlier pieces before its returned final array. Encode asynchronous pushes using the entry's `stringifyWire` before crossing a worker boundary. Keep decimal integers and SQL real literals intact. `turn(batch)` is also available for in-process callers. Dispose the runtime when unloading.
