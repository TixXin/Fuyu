# 统一搜索与「搜索来源」接缝

> 日期：2026-11-30，同日按此实现。任务 C191.5（#1339），对应 [路线图](../history/roadmap-plan.md) 阶段 3.5。和「动作」格式（[actions.md](actions.md)）第四节 `keyword`、第六节 `search` 入口对齐。

## 一、要做什么

一个快捷键、岛上一个输入框，聚合应用、文件、插件命令、剪贴板、待办、计算与单位换算，中英文和拼音都能搜。按「开放优先」做成宿主接缝：

- **宿主**（内置插件 `search`）：快捷键、岛上的输入框和结果列表、来源之间的排序与去重、拼音匹配、超时与取消。
- **来源**：插件经接缝 `search.sources` 注册；内置的剪贴板、待办在各自插件里注册，插件命令由 `search` 自己从 `commands/v1` 读；应用、文件、计算由官方插件 `@fuyu/launcher`、`@fuyu/file-search`、`@fuyu/calculator` 的新版注册。不把插件代码搬进主程序，没装这三个插件时其余来源照常。

## 二、名字（对外契约，写进 [contracts.md](../contracts.md)）

| 东西 | 名字 |
|---|---|
| 内置插件 | id `search`，代码 `src/desktop/ui/features/search/`，没有 Rust 后台（`background: []`） |
| 接缝 | 宿主注入名 `search.sources`，访问器 `ctx.searchSources` |
| 服务 | `search/v1`（窗口用）：方法 `open()`、`sources()`、`catalog()`、`query()`、`run()`；事件 `changed`、`results`、`open` |
| 命令 | `search` 插件的 `open`（全局快捷键，默认 `Ctrl+Alt+Space`，Mac 上是 ⌃⌥⌘Space，见第八节） |
| 岛上页面 | id `search`，`onDemand: true`（`IslandPageMeta` 新字段：不进页头、Alt+数字、页面循环和关页面后的回退，只被命令打开） |
| localStorage | `fuyu-search-usage`（岛窗口，选过的结果和次数，见第六节） |

## 三、两种来源

| | 目录型（`items`） | 查询型（`search`） |
|---|---|---|
| 适合 | 条目有限、能一次列全：应用、命令、待办、剪贴板最近 50 条、动作 | 条目太多或要现算：文件、计算、网络结果 |
| 谁来匹配 | 窗口在本地匹配（含拼音），宿主不加载拼音词典 | 来源自己按输入找，宿主不再过滤 |
| 什么时候调 | 搜索页打开时取一次（宿主缓存，来源报 `changed` 或过了 `cacheMs` 后作废，默认 60 秒） | 每次输入变化（窗口防抖 80 ms） |
| 拼音 | 窗口用 `src/desktop/ui/lib/pinyin`（`pinyin-pro`，岛上已有懒加载） | 来源自己决定（文件名交给 Everything / Spotlight） |

为什么把拼音放窗口：`pinyin-pro` 进宿主要多约 10 MB 常驻堆；目录型条目一共几百条，窗口本地匹配一次不到 1 ms，也省掉每个键往返一次宿主。

一个来源可以两样都有（例如目录给常用项，查询给其余的）。

## 四、注册

```js
// 宿主代码；package.json 的 fuyu.inject.optional 里写 "search.sources"，导出的 inject 里不写
export function apply(ctx) {
  ctx.inject(["search.sources"], (inner) => {
    inner.searchSources.register({
      id: "@someone/notes",
      label: { "zh-CN": "笔记", en: "Notes" },
      icon: "notebook",
      items: () => notes.map((note) => ({ id: note.id, title: note.title, keywords: note.tags })),
      run: (item) => openNote(item.id),
    });
  });
}
```

`ctx.inject([...], fn)` 让来源在 `search` 插件就绪时注册、被关掉时撤销，插件自己照常启动（`search` 被关掉、或旧版浮屿没有这个接缝时，插件的其余功能不受影响）。

导出的 `inject` 里写 `"search.sources": { required: false }` 现在也行：浮屿给 Cordis 打了本地改动（`vendor/README.md`「本地改动」），可选的服务没人提供时插件照常启动，出现、消失时插件重启一次。但在这个改动之前的浮屿上，这样写会让整个插件一直停在等待，统一搜索被关掉时插件就起不来（实测见 `tests/unit/tools/search-host.test.mjs` 的官方插件那条），所以要照顾旧版浮屿的插件仍用 `ctx.inject([...], fn)`。TypeScript 插件的 `Context` 类型没有 `inject`，官方插件用一个小函数包一下（`plugins/v3/official/launcher/src/searchSource.ts` 的 `withSearchSources`）。

### 来源（`register(spec)` 的参数）

| 字段 | 必填 | 说明 |
|---|---|---|
| `id` | 是 | 全局唯一。第三方用自己的包名（`@someone/notes`），一个插件有几个来源时加 `#`：`@someone/notes#tags`。已被别的来源占用时 `register` 抛 `conflict` |
| `label` | 是 | `{ "zh-CN", en }`，结果右侧显示的来源名 |
| `icon` | 否 | 条目没写图标时用的，写法见下面「图标」 |
| `keyword` | 否 | 触发词，1–12 位小写字母或数字。输入 `<触发词> 空格 …` 时只问这个来源，空格后面的部分当作输入。和别的来源撞了，先注册的那个算，后来的那个的触发词不生效（`sources()` 里标 `keywordTaken`） |
| `order` | 否 | 分数一样时的先后，小的在前，默认 100 |
| `items()` | 二选一 | 目录型：返回条目数组（或 Promise），最多 2000 条，超出截掉 |
| `search(query, options)` | 二选一 | 查询型：`query` 是 `{ text, locale, id? }`（`id` 只在重找固定项时有，见「执行」），`options` 是 `{ signal, limit }`；返回条目数组，最多 20 条 |
| `minLength` | 否 | 查询型：输入至少几个字才问它，默认 1 |
| `timeoutMs` | 否 | 查询型：等多久，默认 800 ms，最多 3000 ms |
| `cacheMs` | 否 | 目录型：宿主把 `items()` 的结果留多久，0–60000 ms，默认 60000；每次打开都要新数据的（剪贴板、待办）写 0 |
| `run(item, context)` | 否 | 回车或点击时调，`item` 是来源自己返回的那个对象，`context` 是 `{ locale, text }`（`text` 是触发词后面的输入或整段输入）。返回值见下面「执行」。不写时，条目带 `copy` 就复制它，否则不可执行 |

`register` 返回撤销函数；插件停用时自动撤销。目录变了调 `ctx.searchSources.changed(id)`，下一次取目录时重新调 `items()`（窗口开着搜索页时会立刻重取）。

### 条目

| 字段 | 必填 | 说明 |
|---|---|---|
| `id` | 是 | 来源内唯一，最多 200 字 |
| `title` | 是 | 最多 200 字 |
| `subtitle` | 否 | 第二行，最多 300 字（路径、快捷键、所在文件夹） |
| `icon` | 否 | 同来源的 `icon` |
| `keywords` | 否 | 搜索别名，最多 16 个、每个最多 64 字，只参与目录型匹配 |
| `keyword` | 否 | 这一条自己的触发词，1–16 个字，不含空格、`{`、`}`、`\|`，不分大小写（动作用：`gh tauri` 直接选中「用 GitHub 搜」并把 `tauri` 当输入） |
| `score` | 否 | 查询型：0–1，来源自己算的匹配度，默认 0.5。计算器的结果给 1 |
| `dedupe` | 否 | 去重键：几个来源给出同一个东西（同一个应用的路径）时只留分数高的那条 |
| `copy` | 否 | 来源没写 `run` 时回车复制这段文字（计算结果） |

宿主把不认识的字段丢掉，超长的截断，`id` / `title` 不是字符串的条目丢掉。

### 图标

和动作、岛页面同一套写法：一个固定名单里的 lucide 名字（`app-window`、`file`、`folder`、`terminal`、`calculator`、`clipboard`、`list-todo`、`notebook`、`globe`、`search`、`zap`、`star`、`settings`、`music`、`calendar`、`wand`），`emoji:<表情>`，`text:<1–3 个字>`。名单外的名字用来源的图标，再没有用 `search`。不收图片和地址：结果每个键都要重画，图片解码太慢，也免得来源经图片地址把输入带出去。

## 五、一次搜索怎么走

```mermaid
sequenceDiagram
  participant I as 岛（搜索页）
  participant S as 宿主 search 插件
  participant A as 目录型来源
  participant Q as 查询型来源
  I->>S: catalog()（页面打开时）
  S->>A: items()（有缓存就不调）
  S-->>I: 全部目录条目 + 来源列表
  Note over I: 每个键：本地拼音匹配目录条目
  I->>S: query({ seq, text, source? })（防抖 80 ms）
  S->>Q: search(query, { signal })（并发，各自 timeoutMs）
  S-->>I: 250 ms 内答完的结果 + 还在等的来源
  S-->>I: 事件 results（同一个 seq，晚到的来源）
  I->>S: run({ source, id, text })（回车）
```

- **取消**：新的 `query` 一到，上一个 `seq` 的 `signal` 全部 `abort()`，它晚到的结果丢掉；窗口只认最新的 `seq`。页面关掉时窗口发一次空输入的 `query`，等同取消。
- **超时**：查询型来源超过自己的 `timeoutMs` 就当作没有结果，`sources()` 里记下 `lastError: "timeout"` 和耗时。抛错同样只影响它自己。
- **目录**：`catalog()` 并发调各来源的 `items()`，每个最多等 1500 ms，没答的这次先不给，答了缓存起来（来源的 `cacheMs` 再短也留 5 秒）并发一次 `changed`，开着的搜索页马上补上。来源在 `items()` 还没答完时说自己变了，这次的结果不算数，重新取。
- **触发词**：窗口先看输入是不是以 `<触发词> ` 开头：是来源的触发词，只匹配这个来源（目录型在本地筛、查询型只问它）；是条目的触发词，把这一条顶到第一，`run` 收到的 `text` 是空格后面那段。
- **执行**：`run({ source, id, text })` 只认最近一次 `catalog()` / `query()` 给出去的条目（宿主按 `source` + `id` 记着最近 500 条）；不记得时，窗口带来的 `title` 会连同 `id` 拿去再问一次有 `search` 的来源（不看 `minLength`；来源可以按 `id` 直接给出那一条，固定的文件重启后还能打开），还是没有就报 `not-found`；执行最多等 10 秒。

`run` 的返回值（都可省）：

| 字段 | 意思 |
|---|---|
| `keepOpen: true` | 执行后岛不收起（默认收起） |
| `message` | 在搜索页底部显示一句话（最多 120 字），比如「已复制」；带 `message` 时也不收起 |
| `page` | 执行后打开岛上这个页面（待办的「打开待办页」）。宿主原样转给岛，岛只认内置页面 id（`todo`、`calendar`、`music`、`clipboard`、`shelf`、`screenshots`、`timer`、`qq`、`agents`、`translation`），别的忽略 |
| `copy` | 执行后岛把这段文字放进剪贴板（最多 10 万字）；只给 `copy` 时岛收起，同时给 `keepOpen` 时显示「已复制」 |

宿主侧的 `clipboard/v1.copyText` 现在没有 Rust 实现，所以复制交给岛（`navigator.clipboard.writeText`），来源只返回 `copy`。

## 六、排序和去重（在窗口里）

每条的分 = 匹配度 × 100 + 用过的加分。

| 匹配度 | 情况（不分大小写，目录型对 `title` 和 `keywords` 逐个比，取最高） |
|---|---|
| 1.0 | 完全相同 |
| 0.9 | 开头相同 |
| 0.8 | 每个词的首字母（`vsc` → Visual Studio Code）或拼音首字母（`wx` → 微信）开头相同 |
| 0.75 | 全拼开头相同（`weixin` → 微信） |
| 0.6 | 中间包含 |
| 0.4 | 按顺序都出现（`vscd`） |
| 不出 | 都不满足 |

- 查询型条目的匹配度是它自己给的 `score`。
- **用过的加分**：岛窗口在 `fuyu-search-usage` 记 `{ version: 1, items: { "<来源>\u0000<条目>": { count, at } } }`，最多 300 条，满了丢最久没用的。加分 = `min(count, 10) × 2`，24 小时内用过再加 5。
- 分数一样：来源的 `order` 小的在前，再按标题短的在前。
- **去重**：`dedupe` 相同的只留分高的。
- **显示**：最多 8 条（岛上「一眼 + 一下」）。输入为空时列最近用过、现在还在目录里的 8 条。
- 有计算结果（`score` 1）时它就是第一条。

## 七、内置的和官方插件的来源

| 来源 id | 在哪 | 类型 | 回车 |
|---|---|---|---|
| `commands` | `search` 插件，读 `commands/v1.list()` | 目录 | `commands/v1.run`；不列 `search` 自己的命令 |
| `clipboard` | 内置 `clipboard` 插件 | 目录（最近 50 条文字，标题取第一行，`cacheMs: 0`；打码的和超过 4000 字被截断的不收） | 复制这条（`copy`）；粘贴到之前的窗口留给第二动作 |
| `todos` | 内置 `todos` 插件 | 目录（今天没做完的和计划里的，`cacheMs: 0`） | 打开岛上的待办页 |
| `actions` | 内置 `actions` 插件（E84.8） | 目录加查询（`surfaces` 含 `search` 的动作；输入对得上 `accepts.match` 的要文字的动作），见第十一节 | 把输入交给动作运行，要问的交给岛上的动作页 |
| `@fuyu/launcher` | 启动台 1.2.0 | 目录（扫到的应用，`dedupe` 是路径） | 打开应用并记进它自己的「最近」 |
| `@fuyu/file-search` | 文件搜索 1.2.0 | 查询（Windows 走 Everything，Mac 走 Spotlight；至少 2 个字，最多 6 条，超时 1500 ms），触发词 `f` | 打开文件 |
| `@fuyu/calculator` | 计算器 1.2.0 | 查询（算式、单位和汇率换算；纯数字、不含运算符的文字立刻返回空；超时 200 ms），不设触发词，输入算式就出结果 | 复制结果（`copy`，不写 `run`） |

插件清单里声明的 `fuyu.commands` 不用插件改，`commands` 来源直接列出来；运行中注册、清单里没写的命令也列。

## 八、快捷键

- `search` 插件注册命令 `open`，默认快捷键 Windows 上是 `Ctrl+Alt+Space`，Mac 上是 `Ctrl+Alt+Win+Space`，显示为 ⌃⌥⌘Space（Control+Option+Command+Space；`openKeybindingFor(process.platform)` 按平台给），按下后 Rust 先把焦点交给岛（同待办、剪贴板的快捷键，`focus_island_for_shortcut`），再交给宿主执行命令，岛打开搜索页并聚焦输入框。再按一次收起。
- 用户在插件页的命令列表里改键或清空，被别的软件占用时照旧在那里提示冲突，走现有的 `commands/v1.setKeybinding`。不用 `Alt+Space` 是因为它是 PowerToys Run 的默认键（Mac 上 Option+Space 也常被 Alfred、Raycast 占）。Mac 上不用和 Windows 相同的 ⌃⌥Space：系统「选择输入法菜单中的下一个输入法」默认就是它，中文用户常用它切输入法。⌃⌘Space（表情与符号）、⌥⌘Space（访达搜索）、⌘Space（聚焦搜索）、⌥Space（Alfred、Raycast）也都被占，⌃⌥⌘Space 不在系统快捷键表里。
- **和启动台的分工**：启动台的「打开应用启动台」保持不设默认键，它的岛页面留着做「按字母浏览全部应用、管理排除和扫描目录」；找应用、开应用的日常入口改成统一搜索。文件搜索的 `Ctrl+Alt+F` 不变（直接进它的大列表）。

## 九、权限和隐私

- 注册来源要在 `fuyu.inject` 里写 `search.sources`（`fuyu-plugin check` 认这个名字）；市场详情和插件页照常列出它。
- **查询型来源收到每次的输入**。第三方查询型来源由市场审核看它把输入拿去做什么（发到网络的要在说明里写明）；目录型来源收不到输入。
- 宿主不记输入，日志只记来源 id、耗时和成败；`fuyu-search-usage` 只存来源 id 和条目 id，不存输入。
- 剪贴板来源只给文字条目，跳过被打码的（`masked`）记录。
- `search/v1` 看调用方（D259 的后续）：目录型来源可以带 `access(caller)`，抛错就不给这个调用方（剪贴板来源用它查 `clipboard:read` 授权；内置来源用，不写进公开文档），命令的限制在 `src/desktop/ui/features/search/host/callerGate.mjs`。剪贴板条目只给浮屿自己的窗口、内置插件、手机远控和有 `clipboard:read` 授权的插件，接管 `search.sources/v1` 的插件也一样；手动安装的插件不能经 `run` 跑别的插件的命令（和 `commands/v1` 一致）；插件经 `run` 启动的动作先问用户，由宿主的来源标记判断（D270，见 [actions.md](actions.md)）。待办、市场、应用、文件来源没有对应的权限，照旧给所有插件。

## 十、`search/v1` 服务

| 方法 | 参数 | 返回 |
|---|---|---|
| `open({ query? })` | `query` 合成一行、最多 500 字（C191.3，划词动作条的「搜索」用） | `{ opened: true }`，岛打开搜索页并把 `query` 填进搜索框 |
| `sources()` | 无 | `{ sources: [{ id, label, icon, keyword, keywordTaken, order, kind: "catalog" \| "query" \| "both", lastError, lastMs }] }` |
| `catalog({ locale? })` | `locale` 是 `zh-CN` / `en`，转给 `items()` | `{ sources, items: [{ source, id, title, subtitle?, icon?, keywords?, keyword?, dedupe? }] }` |
| `query({ seq, text, source?, locale? })` | `seq` 递增整数；`text` 最多 500 字；`source` 只问这一个 | `{ seq, items: [{ source, id, title, subtitle?, icon?, score, dedupe? }], pending: [来源 id] }` |
| `run({ source, id, text?, locale? })` | | `{ keepOpen, message, page, copy }` |

| 事件 | 载荷 |
|---|---|
| `changed` | `{}`：来源增减或目录作废 |
| `results` | `{ seq, source, items }`：晚到的查询结果 |
| `open` | `{ query }`：要岛打开搜索页；快捷键触发时 `query` 是空字符串，岛已经开着搜索页时收起；带文字时填进搜索框 |

错误码：`bad-params`、`permission-undeclared` / `forbidden`（`run`，见第九节）、`conflict`（注册时 id 已被占用）、`not-found`、`timeout`、`failed`。

## 十一、和动作对齐（E84.8）

E84.8 起，动作执行器 `actions` 注册来源 `actions`（目录型加查询型，`order` 50，`cacheMs: 0`，代码在 `src/desktop/ui/features/actions/host/searchSource.mjs`）：

- **目录**：每个 `surfaces` 含 `search`、能在本机用、没被关掉的动作一条，`id` 是动作 id，`title` / `icon` / `keyword` 直接从动作文件来，`keywords` 是另一种语言的标题加动作的 `keywords`，`subtitle` 是说明，有触发词时后面加 `<触发词> …` 提示，`dedupe` 是 `action:<动作 id>`。动作增删改、开关时调 `changed("actions")`。
- **查询**：要文字、写了 `accepts.match` 的动作，输入整段对得上时作为结果给出（`score` 0.65，同样的 `dedupe`），和剪贴板里只给对得上的动作一样；没写 `match` 的动作不跟着每次输入出现。
- **运行**：`run(item, { text })` 把 `text`（有触发词时是后面那段，否则是整段输入）当 `{{input}}`，以 `surface: "search"` 跑。要文字的动作先按 `accepts` 核对：没有文字或对不上时回 `message`（「「大写」用不了这段文字」），不跑。回 `needs-params` / `needs-secrets` / `needs-confirm` 时回 `keepOpen: true`，岛上的动作页听 `run` 事件来问（[actions.md](actions.md) 第十九节），问完带着 `surface: "search"` 重跑；`done`、`failed` 回空对象让岛收起，结果卡、出错卡在收起条上。动作跑超过 8 秒时先回空对象收起（搜索的 `run` 10 秒超时），动作在后面接着跑，收起条显示「正在运行」。
- 条目的 `keyword` 为此放宽：1–16 个字，不含空格、`{`、`}`、`|`，转成小写（和动作文件的 `keyword` 规则一致，`gh`、`翻` 都行）；来源自己的 `keyword` 仍是 `[a-z0-9]{1,12}`。

## 十二、第一版不做

- 来源开关和排序的设置页（先靠插件开关）。
- 结果的第二动作（`Ctrl+回车` 打开所在文件夹、`Tab` 进详情）。
- 图片图标、预览面板。
- 网络搜索、AI 问答的兜底条目（等 C191.2 快问）。

## 十三、等你定的事

| # | 问题 | 推荐 |
|---|---|---|
| 1 | 默认快捷键 | **已定（2026-12-01，用户）**：`Ctrl+Alt+Space`；Mac 上单独用 ⌃⌥⌘Space，避开切输入法的 ⌃⌥Space（第八节）。原推荐的 `Alt+Space` 和 PowerToys Run、Alfred、Raycast 撞键 |
| 2 | 第三方查询型来源收到每次输入，还是只在触发词后收到 | 先收到每次输入（同 Raycast、Alfred），靠审核把关 |
