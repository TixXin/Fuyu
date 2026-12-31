# 「动作」格式（方案）

> 日期：2026-11-30。状态：**已实现（方案 2026-11-30 定，文末六项都按推荐；E84 完成）**，任务 E84（#1340），子任务 E84.1–E84.8 对应第十四节的 8 步。对应 [路线图](../history/roadmap-plan.md) 阶段 4.1。
>
> 前提：路线图「等你定的事」第 5 项已定（2026-11-30），只做浮屿自己的动作格式，不兼容 uTools / Raycast 插件。
>
> 校验库已实现（E84.1，2026-12-01），实现时定下的细节见第十七节。

## 一、要解决什么

现在想给浮屿加一个小功能，只有写插件一条路：要会 Node、React、`fuyu-plugin build`，还要过一次完整的源码审核。可是用户想要的很多东西其实只是几步串起来：

- 选中一段文字，用 GitHub 搜一下
- 把剪贴板里的时间戳换成日期再复制回去
- 把选中的段落让 AI 总结一句，加成今天的待办
- 点一下按钮，在某个文件夹里跑一条部署命令

「动作」就是给这一类需求的格式：一个 JSON 文件，写一串固定类型的步骤，不写代码。普通用户能在设置里点出来，作者能分享，市场能很快审完。

**目标**：阶段 4 完成标准里的「第三方插件 + 动作 ≥ 30」，大部分预期由动作贡献。

## 二、参照

| 产品 | 做法 | 借什么 | 不借什么 |
|---|---|---|---|
| Quicker 动作 | 可视化步骤编辑器，动作库在线分享，一键导入 | 步骤列表、分享即导入 | 它的步骤有循环、分支、C# 表达式，太重 |
| Alfred Workflows | 用连线把输入、动作、输出串成图 | 关键词触发、输入从搜索框来 | 连线图对普通用户太难 |
| Raycast 脚本命令 | 一个脚本文件，开头注释写标题、图标、参数 | 参数在运行时问用户、结果显示方式分几档 | 本质还是运行任意脚本，审不了 |

结论：**线性步骤 + 模板变量 + 固定的步骤类型**。不做分支和循环。只要内容是线性的、能静态分析，市场就能自动推出「它会做什么」。

## 三、核心决定

1. **动作是一个 JSON 文件**，后缀 `.fuyu-action.json`（导出给别人的文件改用单段后缀 `.fuyuaction`，内容不变，见第二十节）。跟插件清单、主题文件一样用 JSON；用户在设置里的编辑器里点出来，不用手写。
2. **步骤类型是固定的一张表**（见第五节），没有能执行任意代码的步骤。拼接数据只靠 `{{变量}}` 模板，没有表达式语言。
3. **由一个内置插件 `actions` 执行**，跑在宿主（Node）里。每种步骤都转发给已有的服务（`commands/v1`、`translator/v1`、`todos/v1`、`clipboard/v1`、`ctx.http`），不另造能力。
4. **作者不写权限，校验器从步骤推出来。** 插件的代码没法完全静态分析，所以要作者自己声明 `network`；动作的内容是完全已知的，推出来的结果不会和实际行为对不上。为此规定：网址的协议和域名必须写死，模板只能出现在路径和查询参数里。
5. **按步骤分风险等级**：等级决定安装、运行时要不要确认，以及市场审核走哪一档。
6. **市场直接收 JSON 文件**，不用提交号构建；随市场索引一起签名，冷静期、撤销名单这些规则照旧。

## 四、文件长什么样

例子：选中一段文字，让 AI 总结成一句话，再加成今天的待办。

```json
{
  "format": 1,
  "id": "@someone/summarize-to-todo",
  "version": "1.0.0",
  "title": { "zh-CN": "总结成待办", "en": "Summarize to to-do" },
  "description": { "zh-CN": "把选中的文字总结成一句话，加到今天的待办", "en": "Summarize the selection into one line and add it to today's to-dos" },
  "icon": "list-plus",
  "keywords": ["待办", "总结", "todo", "summary"],
  "engines": { "fuyu": ">=0.8.0" },
  "accepts": { "input": "text", "minLength": 20 },
  "surfaces": ["selection", "clipboard", "search"],
  "steps": [
    { "id": "sum", "type": "ai", "task": "summarize", "text": "{{input}}" },
    { "type": "todo", "title": "{{steps.sum}}", "note": "{{input}}" },
    { "type": "show", "text": { "zh-CN": "已加到今天：{{steps.sum}}", "en": "Added: {{steps.sum}}" } }
  ]
}
```

### 顶层字段

| 字段 | 必填 | 说明 |
|---|---|---|
| `format` | 是 | 格式版本，现在是 `1`。以后只加可选字段；不认识的字段给告警，不报错 |
| `id` | 是 | 市场上的动作：`@<GitHub 用户>/<名字>`，规则同插件名（[市场规则](../../plugins/market-rules.md#名字)）。用户自己建的：`local/<随机 8 位>` |
| `version` | 市场上的必填 | semver。本地动作可以不写 |
| `title` | 是 | 市场上的要有 `zh-CN` 和 `en`；本地动作可以是一个字符串 |
| `description` | 市场上的必填 | 一句话，同上 |
| `icon` | 否 | 和页面图标同一套写法（`fuyu-island-pages` 的 `icons`）：lucide 图标名、`emoji:<表情>`、`text:<1–3 个字>`。不收图片，所以动作永远是一个纯文本文件 |
| `keywords` | 否 | 搜索别名，最多 16 个 |
| `keyword` | 否 | 统一搜索里的触发词，例如 `gh`：输入 `gh tauri` 时直接把 `tauri` 当作输入 |
| `engines.fuyu` | 市场上的必填 | 兼容的浮屿版本 |
| `platforms` | 否 | `windows`、`macos`；不写表示都能用。用了 `run` 步骤的建议写 |
| `accepts` | 否 | 要什么输入，见下文。不写等于 `{ "input": "none" }` |
| `params` | 否 | 运行前问用户的参数，最多 4 个，见下文 |
| `surfaces` | 否 | 出现在哪些入口，见第六节。不写时按 `accepts` 推：要文字的进划词、剪贴板、搜索；不要输入的进搜索和岛上按钮 |
| `keybinding` | 否 | 默认全局快捷键，和插件命令共用冲突检查 |
| `steps` | 是 | 1 到 20 步，按顺序执行 |

### 输入：`accepts`

```json
"accepts": { "input": "text", "match": "url", "minLength": 1, "maxLength": 20000 }
```

- `input`：`none` 或 `text`。第一版只收文字，图片和文件留到以后（见第十二节）。
- `match`：可选，判断这个动作在当前输入下出不出现。取值是 `url`、`email`、`number`、`path`、`json`、`timestamp` 中的一个，或者 `{ "regex": "…" }`。剪贴板接缝里插件写的是 `match(item)` 函数，动作没有代码，所以只能是这种声明式写法。
- 正则长度不超过 200，执行时限 50 ms，超时当作不匹配，防止回溯卡住岛。

### 运行前问的参数：`params`

```json
"params": [
  { "id": "lang", "label": { "zh-CN": "目标语言", "en": "Target language" }, "type": "select", "options": ["en", "ja", "zh-CN"], "default": "en", "remember": true }
]
```

- `type`：`text`、`number`、`select`、`boolean`。
- `remember: true`：记住上次的值，下次直接用，不再问（参数旁边有个小齿轮可以改）。
- 有 `params` 又没勾 `remember` 的动作，运行时先在岛上弹一个小表单。

### 模板变量

步骤里的字符串可以用 `{{…}}`：

| 变量 | 是什么 |
|---|---|
| `{{input}}` | 输入：选中的文字、剪贴板这一条、搜索框里触发词后面的部分 |
| `{{params.<id>}}` | 参数的值 |
| `{{steps.<id>}}` | 前面某一步的输出（那一步要写 `id`） |
| `{{prev}}` | 上一步的输出 |
| `{{now}}` / `{{today}}` | 现在的时间（ISO 8601）/ 今天的日期（`YYYY-MM-DD`） |
| `{{secret.<名字>}}` | 这个动作存的密钥，**只能用在 `http` 步骤的请求头和请求体里** |

过滤器用 `|` 接在后面，固定几种：`url`（网址编码）、`json`（转成 JSON 字符串字面量）、`trim`、`lower`、`upper`、`first-line`、`truncate:<n>`。没有别的计算。

模板替换只做一遍：替换出来的值里如果又含 `{{…}}`，原样当文字，不会被再替换一次。

## 五、步骤类型

| 类型 | 字段 | 输出 | 转给 | 风险 |
|---|---|---|---|---|
| `transform` | `op`（`trim`、`upper`、`lower`、`replace`、`extract`、`url-encode`、`url-decode`、`base64-encode`、`base64-decode`、`json-format`、`json-get`、`timestamp-to-date`、`date-to-timestamp`、`template`）、`text`、各 `op` 自己的参数（`pattern`、`replacement`、`path`……） | 变换后的文字 | 执行器自己做 | 无 |
| `show` | `text`、`actions?`（`copy`、`paste`、`todo`） | 无 | 岛上的结果卡（`island.notice/v1`） | 无 |
| `copy` | `text` | 无 | `clipboard/v1.copyText` | 无 |
| `paste` | `text`、`enter?` | 无 | `clipboard/v1.pasteText` | 低 |
| `openUrl` | `url` | 无 | 系统默认浏览器 | 低 |
| `todo` | `title`、`date?`、`project?`、`note?` | 新待办的 id | `todos/v1.add` | 低 |
| `note` | `append` | 无 | `todos/v1.setNote({ append })` | 低 |
| `http` | `method`、`url`、`headers?`、`body?` 或 `json?`、`pick?`（取 JSON 里的一项）、`timeoutMs?` | 响应正文，或 `pick` 取到的值 | 宿主 `ctx.http` | 中 |
| `ai` | `task`（`summarize`、`polish`、`grammar`、`translate`，同 `translator/v1.rewrite` 的任务）或 `prompt`（转成 `custom`），二选一；`text` | 模型回答 | `translator/v1.rewrite`（模型和密钥用「设置 › AI 服务」里的） | 中 |
| `command` | `plugin`、`command`、`args?` | 命令的返回值（转成文字） | `commands/v1.run` | 中 |
| `run` | `program`、`args`（数组）、`cwd?`、`stdin?`、`timeoutMs?` | 标准输出 | 宿主 `child_process.execFile` | 高 |

每种步骤的硬规定：

- **`openUrl`、`http`**：协议只能是 `https`、`http`（`openUrl` 另外允许 `mailto`），协议和域名要写死，模板只能出现在路径、查询参数和 `#` 后面。所以「这个动作会连哪些域名」校验时就能列全。
- **`http`**：响应最大 1 MB，超时默认 10 秒、最多 30 秒。不跟随跳转到别的域名。
- **`ai`**：用户没配模型，或「AI 功能」总开关关着时，这一步报「还没设置 AI」，给一个「去设置」按钮。结果卡上标出这次走的是本地模型还是云端，和阶段 3 的快问一致。
- **`command`**：插件没装或没开时报错，并给出市场里的安装按钮。校验器把用到的插件列进「它会做什么」。
- **`run`**：
  - `program` 必须写死，不能用模板。
  - 参数是数组，不走 shell，所以 `{{input}}` 不管写成什么都只是一个参数，拼不出第二条命令。
  - 输出按 UTF-8 读；不是合法的 UTF-8 时，Windows 上改按系统代码页（注册表 `OEMCP`，中文 Windows 是 936）读。
  - 超时默认 15 秒、最多 60 秒；输出最多 1 MB；不继承浮屿的环境变量里含 `TOKEN`、`KEY`、`SECRET` 的项。
- **整个动作**：总时长 60 秒，岛上随时可以取消。出错就停在那一步，岛上写明第几步、什么类型、为什么失败。运行中被删掉、关掉或被市场撤回时，正在执行的那一步做完就停（`turned-off`，C350）；这一种从剪贴板、选中文字启动的也在岛上出卡，别的结果仍不出。

## 六、出现在哪里（`surfaces`）

| 值 | 入口 | 输入从哪来 | 依赖 |
|---|---|---|---|
| `clipboard` | 剪贴板弹窗 `Ctrl+K` 面板、岛内剪贴板行菜单 | 那一条剪贴板文字 | 已有接缝 `clipboard.actions`，`actions` 插件替每个动作注册一项 |
| `selection` | 划词动作条 | 选中的文字 | 已有接缝（C191.3）：同一个 `clipboard.actions`，动作写 `surfaces: ["selection"]`，见 [text-actions.md](../../features/text-actions.md) |
| `search` | 统一搜索 | 搜索框文字（有 `keyword` 时是触发词后面的部分） | 已有接缝（C191.5）`search.sources`，`actions` 插件注册来源 `actions`（E84.8，见 [search.md](search.md) 第十一节） |
| `island` | 侧边翼快捷条按钮（`side-dock.action/v1`），以后可以加自定义面板里的组件 | 无，或运行前问参数 | 已有插槽；一个插件最多 2 个按钮，给 `actions` 放宽到用户自选的 4 个；另做自定义面板里的「动作」组件（见第十五节第 5 项） |
| `hotkey` | 全局快捷键 | 当前选中的文字（取不到时用剪贴板） | 已有命令快捷键的机制 |

第一版先做了 `clipboard`、`island`、`hotkey` 三个入口；阶段 3 的划词动作条（C191.3）和统一搜索（C191.5）开出接缝后，E84.8 接上 `selection` 和 `search`。动作文件不用改，`surfaces` 里写着的入口出现后自动生效。

## 七、执行器：内置插件 `actions`

按「万物皆插件」的做法，动作的执行器做成一个内置插件，代码放在 `src/desktop/ui/features/actions/`：

- **host**：读动作文件、校验、按入口注册（`clipboard.actions`、命令、以后的划词和搜索接缝）、逐步执行。
- **island**：参数小表单、结果卡、出错提示。
- **settings**：「动作」设置页和编辑器（见第十节）。

存放：

- 动作文件放在 `actions` 插件的数据目录 `actions/` 下，一个动作一个文件，文件名是 id 换成安全字符后的样子。
- 从市场装的动作另外记下来源、版本和 SHA-256，供自动更新和撤销用。
- 动作是用户自己的内容，跟着设置备份和跨设备同步走（不含密钥）。（第十五节第 3 项）

运行时不常驻：没有动作在跑时，执行器只占已注册接缝的那几行内存，不起定时器，不监听任何东西。

日志只记动作 id、第几步、类型、耗时和成败，**不记输入、输出和请求内容**。

## 八、风险等级和确认

一个动作的等级是它所有步骤里最高的那一级。

| 等级 | 步骤 | 装 / 导入时 | 第一次运行 | 之后 |
|---|---|---|---|---|
| 无 / 低 | `transform`、`show`、`copy`、`paste`、`openUrl`、`todo`、`note` | 列出「它会做什么」 | 直接跑 | 直接跑 |
| 中 | `http`、`ai`、`command` | 同上，另列出域名、用不用 AI（本地 / 云端）、调哪些插件 | 确认一次 | 直接跑；新版本多了域名或插件时再确认一次 |
| 高 | `run` | 同上，另列出完整命令行 | 确认一次，显示这次的完整命令行 | 每次都显示要跑的命令行，用户可以在这个动作上勾「以后不再问」 |

「它会做什么」由校验器从步骤推出来，写成用户能懂的话，参考 [plugin-security.md](../../research/plugin/plugin-security.md) 4.1 节的建议，写具体后果：

- 「会把选中的文字发给 api.github.com」
- 「会把文字交给云端 AI（你在「设置 › AI 服务」里选的 DeepSeek）」
- 「会在你的电脑上运行 `git pull`」

**密钥**：`http` 步骤要用 API Key 时，写 `{{secret.<名字>}}`。动作装上后，设置页提示「还差一步：填 <名字>」，值经 `secrets/v1` 存进系统凭据，按动作 id 分开。密钥只能出现在 `http` 的请求头和请求体里，校验器拒绝出现在其他地方的 `{{secret.*}}`，免得被复制、显示或拼进网址里泄露。

**为什么比插件好审**：没有任意代码；连哪些域名、跑哪条命令都写死在文件里；`run` 不走 shell，拼不出注入。剩下要人看的只有一件事：这串步骤合不合理。

## 九、市场

### 提交和审核

- 作者往 `TixXin/fuyu-plugins` 提 PR，把文件放在 `actions/<GitHub 用户>/<名字>.fuyu-action.json`。不用构建，也不用提交号。
- 市场 CI 校验格式，推出等级和「它会做什么」，贴进 PR：
  - **绿**：只有无 / 低风险步骤。
  - **黄**：有中风险步骤；或首次上架；或比上一版多了域名、插件、密钥或 AI。
  - **红**：校验不过；不是两格缩进、结尾一个换行的 JSON；`id` 和文件位置对不上；版本号不比上一版新；或带 `run` 步骤（第一版市场不收，见第十五节第 4 项）。
  - 分档代码是 `@fuyu/plugin-market` 的 `reviewActionText`（E84.6），市场 CI 和岛共用；作者怎么提交见[上架一个动作](../../plugins/actions.md)。
- 每个版本仍由维护者点批准，和插件一样（[审核看什么](../../plugins/review.md)）。协作者和「信任作者」的绿档自动批准规则同样适用。
- 因为是一屏能看完的 JSON，批准一个绿档动作预计 1 分钟以内，这就是比插件快的地方。

### 索引

`index.v3.json` 顶层加可选字段 `actions`，和 `bundles` 一样，旧岛屿会忽略它。下面是 E84.6 实际定下的格式，字段表见 [v3-market.md](v3-market.md#动作actions)：

```json
"actions": [
  {
    "id": "@someone/summarize-to-todo",
    "publisher": { "github": "someone", "official": false },
    "versions": [
      {
        "version": "1.0.0",
        "url": "https://raw.githubusercontent.com/TixXin/fuyu-plugins/<提交>/actions/someone/summarize-to-todo.fuyu-action.json",
        "sha256": "…",
        "size": 912,
        "engines": { "fuyu": ">=0.8.0" },
        "risk": "medium",
        "title": { "zh-CN": "总结成待办", "en": "Summarize to to-do" },
        "description": { "zh-CN": "让 AI 总结选中的文字，存成一条待办", "en": "Summarize the selection with AI and save it as a to-do" },
        "icon": "list-plus",
        "publishedAt": "2027-03-10T00:00:00Z",
        "reviewedAt": "2027-03-10T00:00:00Z"
      }
    ],
    "firstPublishedAt": "2027-03-10T00:00:00Z"
  }
]
```

- 文件内容不进索引，只放钉在提交上的地址、SHA-256 和卡片要用的标题、简介、图标。下载走和插件一样的源与镜像，下载后先校验哈希。
- 文件必须是两格缩进的 JSON，所以岛把文件重新写一遍算出的哈希和索引一样，靠它认出装的是市场上的哪一版，不用另记「从市场装过」。
- 3 天冷静期、选版本、撤销名单（`revoked.v3.json` 加 `actions`）都沿用插件的规则。
- 校验代码放进 `packages/plugin-market`，市场 CI 和岛共用一份。

### 市场页

- 插件市场里多一个分类「动作」，卡片用动作的图标和标题，不要求截图。
- 详情页显示：步骤列表（编辑器的只读视图）、「它会做什么」、出现在哪些入口、版本记录。`fuyu://action/install/<id>` 打开的也是这个详情。
- 实现在 `src/desktop/ui/features/actions/settings/market/`，市场页 `PluginMarketView` 只接上分类和弹窗（E84.6）。
- 套装（`bundles`）以后可以同时放插件和动作。第一版不做。

## 十、编辑器

设置窗口新增一页「动作」（在侧栏「扩展」下，和插件、插件市场放一起）：

- **列表**：本地动作和从市场装的动作；每行可以开关、改快捷键、运行、导出、删除。
- **新建**：从空白或从模板开始（「用某网站搜」「改格式后复制」「问 AI」「跑一条命令」）。
- **步骤编辑**：每种步骤一张表单卡，可以拖动排序；变量用下拉插入，不用记 `{{steps.xxx}}` 怎么写。
- **试运行**：填一段示例输入，逐步显示每一步的输出。`run` 步骤试运行时也要确认。
- **高级**：直接改 JSON，保存前校验。
- 从市场装的动作只读；可以「复制一份来改」，复制出来的变成本地动作，不再跟着市场更新。

以后可以接阶段 4.3 的 AI 生成：用一句话描述，生成一份动作草稿，打开在编辑器里由用户检查后保存。生成结果和手写的一样要过校验和确认。

### 实现（E84.4，2026-12-01）

代码在 `src/desktop/ui/features/actions/settings/`，由 `actions/plugin/settings.tsx` 注册成侧栏「扩展」下的分类 `actions`（插件关掉时这一页跟着撤）。只调 `actions/v1` 和 `commands/v1`；校验和「它会做什么」直接用 `packages/plugin-market/src/actions/` 的 `checkAction`（经 `settings/validator.ts` 相对导入，根目录不依赖 `@fuyu/plugin-market`）。

- 模板在 `templates.ts`：用某个网站搜（`openUrl`，「常用网站」下拉里有 Google、Bing、DuckDuckGo、百度、GitHub、Wikipedia、YouTube、Bilibili、知乎、MDN，选了直接填好网址）、改格式后复制（整理 JSON → 复制 → 显示）、问 AI（总结 → 显示）、跑一条命令（`git --version` → 显示）、空白。新动作的 id 是 `local/` 加 8 位随机字母数字，标题用当时的界面语言写成一个字符串。
- 加一步时的默认内容：前面有带输出的步骤就填 `{{prev}}`，否则要文字的动作填 `{{input}}`；网址里用 `{{input|url}}`。只有 `command`、`run` 加上时就不合法（要用户填命令、程序），错误标在那张卡上。
- 变量下拉按位置列出能用的：`{{input}}`（要文字时）、`{{prev}}`（前面有带输出的步骤时）、前面每个带输出的步骤、参数、`{{today}}`、`{{now}}`。选了一个还没名字的步骤时，给那一步自动起名 `step<n>`（重名时加 `_2`）再插入 `{{steps.step<n>}}`；网址字段插入时带 `|url`。
- 校验错误按路径分：`steps[i]…` 标在第 i 张卡上（卡变红、列出原话），其余放在「基本」和顶上的摘要里；有错时「保存」锁住。校验器的错误只有英文，原样显示。
- 拖动只能从卡片左上角的把手开始（避免拖到输入框里的文字），另有上移、下移按钮给键盘用。
- 「高级」切到 JSON 直接改，解析不了时留在 JSON 里并提示；切回表单前先解析。参数（`params`）、图标、平台这些表单里没有的字段只能在 JSON 里改，表单改动时原样保留。
- 试运行：先保存（有改动且校验通过时），再以 `surface: "settings"`、`trace: true` 调 `run`；`needs-params`、`needs-secrets`、`needs-confirm` 在页里问完带 `params`、`confirmed` 和原样的输入重跑（确认会记进本机 `state.json`，和岛上确认一样）。运行中按 `run` 事件的 `top` 显示到第几步（`top` 是动作自己 `steps` 里的位置，分支里的步骤用那个分支的位置，C350），结束后列出每一步的输出、岛上会显示的文字和 AI 在本机还是云端。
- 列表每行：开关（`setEnabled`）、快捷键（有命令时经 `commands/v1.setKeybinding` 录制，`""` 是关掉；本地动作还没有命令时把 `keybinding` 写进动作文件）、试运行（打开编辑器并跳到试运行）、编辑或查看、导出文件和复制链接（E84.5，见第二十节）、删除（连密钥一起）。读不了的文件单列，写出错在哪。
- 从市场装的动作（id 不是 `local/`）只读；「复制一份来改」去掉 `version`、`engines`，换新的本地 id，标题加「（副本）」，打开成新动作，保存后才写文件。

### 官方样板（E84.7，2026-12-01）

10 个官方样板写在 `src/desktop/ui/features/actions/settings/officialActions.ts`，设置「动作」页的「新建动作」下面单列一组「官方样板」，点一个打开一份本地副本（去掉 `version`、`engines`，换 `local/` id，标题、说明保留中英文）。其中 9 个以 `@fuyu/<名字>` 上架市场，文件在市场仓库 `actions/fuyu/`，内容由同一个文件写出（`marketSampleText`，两格缩进、结尾一个换行）：

| 样板 | 市场 id | 风险 | 做法 |
|---|---|---|---|
| 用 GitHub 搜、用必应搜 | `@fuyu/github-search`、`@fuyu/bing-search` | 低 | `openUrl`，网址和「常用网站」下拉里的一样 |
| 时间戳互转 | `@fuyu/timestamp-convert` | 无 | 见下 |
| JSON 格式化 | `@fuyu/json-format` | 无 | `json-format` → `show` |
| Base64 编解码、网址编解码 | `@fuyu/base64`、`@fuyu/url-codec` | 无 | 见下 |
| 总结成待办 | `@fuyu/summarize-to-todo` | 中 | `ai` 总结 → `todo`（第一行作标题，原文进备注） |
| 翻译后复制 | `@fuyu/translate-and-copy` | 中 | `ai` 翻译（目标语言用翻译设置里的方向）→ `copy` |
| 查汇率 | `@fuyu/exchange-rate` | 中 | 参数 `from`、`to`（13 种货币）；`http` 取 Frankfurter 的 `api.frankfurter.dev/v2/rate/<from>/<to>`（欧洲央行每日参考汇率，免密钥），`json-get` 取 `rate`、`date`。格式没有算术，所以只显示「1 USD = x CNY」，不换算金额 |
| 在 VS Code 打开路径 | 不上架（带 `run`） | 高 | Mac：`/usr/bin/open -a "Visual Studio Code" <路径>`；Windows：`rundll32.exe url.dll,FileProtocolHandler vscode://file/<路径>`（`code` 是 `.cmd`，动作不经 shell 跑不了；直接跑 `Code.exe` 会被 15 秒超时连 VS Code 一起杀掉）。新建时按当前系统选，写上 `platforms` |

**两个方向的样板怎么不靠分支**：格式第 1 版没有分支，所以两个方向都算，用 `transform` 的 `replace` 先按输入长什么样把不该走的那一路换成空字符串（Base64、网址的编解码对空字符串不报错）或占位值（时间戳的两个方向对空字符串会报错，用 `0` 和 `2000-01-01` 占位），最后只留对的那一路：

- 网址：带 `%XX` 的解码，其余编码。
- Base64：至少 8 个字、能被 4 整除的 Base64 字符、带字母又带数字或 `+/=` 的解码，其余编码（`password`、`12345678` 这种会被编码）。
- 时间戳：9–13 位整数（可带负号）按秒或毫秒换成本地时间，其余按日期换成秒；最后一步把「输入、两种结果」三行拼起来，用一个带两组括号的正则取 `$1$2`，只有对上的那一组有值。`accepts.match` 只收时间戳和 `YYYY-MM-DD`、`YYYY/M/D` 这类日期。

样板的单元测试在 `tests/unit/actions/actions-official-samples.test.mjs`：每个都过校验器，9 个按 `actions/fuyu/<名字>.fuyu-action.json` 过 `reviewActionText` 不是红档，VS Code 那个是红档（`run`）；纯文本的几个和查汇率（假的 Frankfurter 回复）用执行器跑真实输入。

## 十一、分享（和阶段 4.2 衔接）

- **文件**：导出成 `.fuyuaction`（内容就是动作文件本身），双击或拖进设置页导入。
- **市场链接**：`fuyu://action/install/@<用户>/<名字>`，复用 `market_link.rs` 的解析和「唤起岛 → 打开确认框」流程。
- **本地分享链接**：`fuyu://action/import?d=<base64url(gzip(JSON))>`，长度上限从 512 提到 8 KB，只给动作用。
- 不是从市场来的动作，导入确认上写明「这个动作没有经过浮屿市场的审核」，样式同手动安装 `.fuyu`（[清单和安装包](../../plugins/package.md#三种装法)），之后标「未经审核」。
- 阶段 4.2 的「布局、主题、动作打包成一个文件」是在这之上再包一层，另写方案。

## 十二、第一版不做

- 分支、循环、并行、变量运算。需要这些时请写插件。
- 执行任意 JS 或脚本的步骤。`run` 能跑本机已有的脚本，但脚本内容不进动作文件，所以市场审不到它。
- 图片和文件作为输入、输出（截图、文件架）。第二版再加 `accepts.input: "image" | "files"` 和对应步骤。
- 自动触发（定时、到点、收到通知时跑）。动作只在用户点、按快捷键或选中时运行，和阶段 3「不常驻、按次授权」的原则一致。
- 兼容 Quicker、Alfred、Raycast 的格式（路线图第 5 项已定不做）。

## 十三、对外契约（实现时写进 [contracts.md](../contracts.md)）

- 动作文件格式 `format: 1` 和后缀 `.fuyu-action.json`；导出文件的后缀 `.fuyuaction`
- `fuyu://action/install/…`、`fuyu://action/import?d=…` 两种链接
- `index.v3.json` 的 `actions` 字段、`revoked.v3.json` 的 `actions` 字段
- 内置插件 id `actions`、它的数据目录 `actions/`
- 剪贴板接缝里动作注册项的 id 前缀（`action:<动作 id>`），免得和插件注册的冲突
- 新加的 Tauri 命令和事件（链接接手那部分，照 `take_pending_market_install` 的样子）

## 十四、分步实现

| # | 任务 | 内容 | 依赖 | 大小 |
|---|---|---|---|---|
| 1 | E84.1 | 格式校验和等级推导，放进 `packages/plugin-market`：JSON Schema、模板解析、域名和 `run` 的规则、「它会做什么」的文案；单元测试 | 无 | 中 |
| 2 | E84.2 | 内置插件 `actions` 的 host：读写文件、执行器、`clipboard.actions` 和命令快捷键接入、密钥 | 1 | 中 |
| 3 | E84.3 | 岛上的参数表单、结果卡、出错提示、确认框；回归页 | 2 | 中 |
| 4 | E84.4 | 设置「动作」页和编辑器、试运行；回归页 | 2 | 大 |
| 5 | E84.5 | 导入导出、`fuyu://action/…` 链接（Rust 解析 + 设置窗口接手） | 2、4 | 中 |
| 6 | E84.6 | 市场：索引字段、市场 CI 审核（`fuyu-plugins` 仓库）、市场页「动作」分类和详情 | 1、5 | 大 |
| 7 | E84.7 | 官方样板动作 10 个（用 GitHub 搜选中、用必应搜选中、时间戳互转、JSON 格式化、Base64 编解码、网址编解码、总结成待办、翻译后复制、在 VS Code 打开路径、查汇率），同时当编辑器的模板 | 4、6 | 小 |
| 8 | E84.8 | 接划词动作条和统一搜索 | 阶段 3.2、3.5 | 小 |

1–5 不碰市场仓库，可以先在开发版里用起来；6 上线前，动作只能本地建和用文件分享。

## 十五、已经定下的（2026-11-30，用户定，都按推荐）

| # | 问题 | 定了 | 理由 |
|---|---|---|---|
| 1 | 路线图第 5 项：兼容 uTools / Raycast，还是只做自己的格式 | 只做自己的动作格式 | 兼容层要跟着别人的 API 变 |
| 2 | 文件用 JSON 还是 YAML | JSON | 和插件清单、主题文件一致；用户主要用编辑器，不手写 |
| 3 | 本地动作跟不跟设置备份和跨设备同步 | 跟，不含密钥 | 动作是用户花时间做出来的东西，换电脑应该带过去；文件很小 |
| 4 | 市场第一版收不收带 `run` 的动作 | 第一版不收；本地建的和文件分享的可以用 | 「在你电脑上跑命令」最容易出事，等审核流程跑顺、有了用户反馈再开；先用 `http`、`ai`、`command` 撑起大部分需求 |
| 5 | 岛上按钮放哪 | 两个都做：侧边翼快捷条给 `actions` 放宽到用户自选的 4 个；自定义面板加一个「动作」组件放一组按钮 | 快捷条只在开了三段式侧边翼时有；面板组件所有人都能用 |
| 6 | 冷静期 | 沿用插件的 3 天 | 规则少一条；动作本来就审得快 |

## 十六、风险

| 风险 | 应对 |
|---|---|
| 步骤类型不够用，大家还是去写插件 | `command` 步骤能调任何插件命令，插件作者可以专门出「给动作用的命令」；按第一批动作的需求再加步骤类型，格式只增不改 |
| 动作被用来钓鱼：标题写「翻译」，实际把选中文字发到陌生域名 | 域名写死、「它会做什么」逐条列出；第一次运行要确认；市场审核比标题和步骤；撤销名单可以下架 |
| 编辑器做得太复杂，普通用户还是不会用 | 模板优先、试运行看得见每一步；第一版只把 10 个样板做顺 |
| 和阶段 3 的接缝时间对不上 | 第一版不依赖阶段 3，先上剪贴板、侧边翼按钮和快捷键 |

## 十七、校验库的细节（E84.1 实现时定下的，2026-12-01）

代码在 `packages/plugin-market/src/actions/`，从 `@fuyu/plugin-market` 和不带 Node 依赖的子路径 `@fuyu/plugin-market/actions` 都能导入（岛的网页能直接打包），类型在 `actions/index.d.mts`。岛、执行器、编辑器和市场 CI 都调同一组函数：

| 函数 | 做什么 |
|---|---|
| `checkAction(doc, { kind? })` | 返回 `{ ok, kind, errors, warnings, summary }`。`errors`、`warnings` 都是 `{ path, message }`；`summary` 只在 `ok` 时有。传 `kind: "market"` 时本地 id 报错（市场 CI 用） |
| `checkActionText(text)` | 读文件文本：超过 64 KB 或不是 JSON 直接报错，再走 `checkAction` |
| `summarizeAction(doc)` | 推导：`risk`、`domains`、`plugins`、`ai`、`commands`（带显示用的整行 `line`）、`secrets`、`surfaces`、`sentences`（中英文的「它会做什么」） |
| `parseTemplate`、`renderTemplate`、`renderValue` | 模板解析和替换，执行器直接用，保证校验和执行是同一套规则 |
| `urlTarget(url, schemes)` | 取写死的协议和域名；执行器替换完再调一次，确认域名没变 |

### 顶层和输入

- 本地动作 id 是 `local/` 加 8 位小写字母或数字；市场动作沿用插件名规则。
- 本地动作的 `title`、`description` 和参数的 `label` 可以是字符串，或只写 `zh-CN`、`en` 其中一种；市场动作三者都要两种语言都有。
- `icon`：lucide 图标名（小写加短横线）、`emoji:` 后 1–8 个字、`text:` 后 1–3 个字。
- `keywords` 最多 16 个，每个最多 32 字；`keyword` 1–16 个字，不能有空白、`{`、`}`、`|`。
- `accepts.match`、`minLength`、`maxLength` 只在 `input: "text"` 时能写；`match.regex` 不带标志编译。`accepts.input` 本身写错时只报这一处，不连带报每个 `{{input}}`。
- 参数、步骤 id 和密钥名同一个规则：字母开头，字母、数字、`_`、`-`，最多 32 个。`select` 的 `options` 1–32 个不重复的字符串，`default` 要和类型对得上，其他类型不能写 `options`。
- `surfaces` 写了就不能为空、不能重复。`input: "none"` 的动作不能进 `clipboard`、`selection`（报错）；要文字的动作放进 `island` 给告警（按钮没有输入，`{{input}}` 是空的）。

### 模板

- 写法 `{{ 变量 | 过滤器 | truncate:80 }}`，括号和 `|` 两边可以有空格。`truncate` 按字符（码点）截，`n` 是 1–100000。`first-line` 认 `\r\n`、`\r`、`\n`。
- 没有转义：动作里不能写字面的 `{{`。
- 值不是字符串时转成文字（数字、布尔值直接转，对象转成 JSON），不存在的变量是空字符串，查找不走原型链。
- `{{prev}}` 是**最近一个有输出的**前面步骤的输出，跳过 `show`、`copy`、`paste`、`openUrl`、`note` 这些没有输出的步骤；前面没有有输出的步骤时报错。有输出的是 `transform`、`todo`、`http`、`ai`、`command`、`run`。
- `{{steps.x}}` 只能指前面、有输出的步骤；`{{params.x}}` 要在 `params` 里声明；`input: "none"` 时不能用 `{{input}}`。
- 必须写死、不收模板的字段：`transform` 的 `pattern`、`path`，`http` 的 `pick`，`command` 的 `plugin`、`command`，`run` 的 `program`、`cwd`，以及 `http.json`、`command.args` 里的键名。

### 各步骤补充

- **网址**（`openUrl`、`http`）：协议小写写死；`协议://域名[:端口]` 写完并以 `/`、`?` 或 `#` 结束后才能出现 `{{`；域名里不能有用户名、`\`、`%`、空白；中文域名按 punycode 列出。`mailto:` 后面可以全是模板，不算域名。
- **`http`**：`method` 必填（`GET`、`POST`、`PUT`、`PATCH`、`DELETE`、`HEAD`）；`body` 和 `json` 二选一，`GET`、`HEAD` 不能带；请求头最多 32 个，不能写 `Host`、`Content-Length`、`Transfer-Encoding`、`Connection`、`Cookie`，值要是一行（替换后出现换行由执行器拒绝）；`timeoutMs` 1–30000；`pick` 是 `data.items.0.name` 这样的点路径。
- **密钥**：只能在 `http` 的请求头的值、`body` 和 `json` 的字符串值里；网址、请求头名和其他任何步骤都不行。
- **`ai`**：`task` 是 `summarize`、`polish`、`grammar`、`translate`（`translator/v1.rewrite` 现有的任务，没有 `explain`），或写 `prompt`（执行时用 `custom`），两者只写一个。
- **`command`**：`plugin` 是内置插件 id（如 `todos`）或 `@作者/名字`；不能调 `actions` 自己的命令，免得一个动作借另一个动作藏起风险。`args` 最多嵌套 8 层。
- **`run`**：`program` 一行、写死；`args` 是最多 64 个字符串的数组，里面可以用模板；`cwd` 写死；`stdin` 可以用模板；`timeoutMs` 1–60000。
- **`transform`**：所有 `op` 都要 `text`。`replace` 用 `pattern`、`replacement`、`ignoreCase?`，全部替换；`extract` 用 `pattern`、`group?`（不超过括号组数）、`ignoreCase?`；`json-get` 用 `path`；`timestamp-to-date` 的 `unit` 是 `auto`、`s`、`ms`；`date-to-timestamp` 的 `unit` 是 `s`、`ms`，没写时区的日期按本地时间算，只有日期时是当天 0 点（0.4.2-beta.1 起；之前只有日期的按 UTC 算）。
- **`todo`**：`date` 写死时要是 `YYYY-MM-DD`，也可以用 `{{today}}` 这类模板。
- **`show`**：`text` 是字符串或 `{ "zh-CN", "en" }`；`actions` 是 `copy`、`paste`、`todo` 里不重复的几个。

### 推导

- `domains` 同时列 `http` 和 `openUrl` 的域名（打开带文字的网址也会把文字交给那个网站），排好序；比较新旧版本多没多域名就用它。
- 「你的文字」指 `{{input}}`、参数，以及用到它们的步骤的输出（顺着 `{{steps.x}}`、`{{prev}}` 往后传）。网址或请求里带了它就写「会把你的文字发给 …」，没带写「会连接 …」。
- 句子按步骤顺序、去重；只有 `transform`、`show` 时写「只在本机处理文字、显示结果，不连网，也不改动别的东西」。
- 命令行显示：含空白或引号的参数加双引号，里面的 `"` 写成 `\"`，反斜杠不转义（Windows 路径照原样）。

## 十八、执行器的细节（E84.2 实现时定下的，2026-12-01）

代码在 `src/desktop/ui/features/actions/`：`host/` 是内置插件 `actions` 的宿主部分（默认开，`provides: ["actions/v1"]`），窗口侧只有岛上的一个 `island.runner/v1`（`actions.mirror`，备份同步用）。岛上的表单、结果卡（E84.3）和设置页（E84.4）都还没有，它们只调下面的 `actions/v1`。

### 文件

- 动作文件：插件数据目录（`plugins-v3/data/actions/`）的 `actions/<id 里的 / 换成 ~>.fuyu-action.json`，如 `local~k3m9x2qa.fuyu-action.json`；文件名和里面的 `id` 对不上、读不了或校验不过的都不加载，放进 `list` 的 `broken`（`{ file, id, errors }`），文件留着不动。
- `save` 先把文档写成两格缩进的 JSON，用 `checkActionText` 校验这段文字（和读文件同一条路），不过回 `invalid`，`data.errors` 是校验器的 `{ path, message }`；过了才先写临时文件再改名。
- 本机状态：同一目录的 `state.json`（`{ version: 1, confirmed: { <id>: { risk, content, domains, plugins, ai, always } }, params: { <id>: { <参数 id>: 值 } } }`），记确认过什么、`remember` 的参数上次填了什么。**只在本机**，不进备份和同步：在别的电脑上第一次跑照样要确认。`content` 是确认时动作 `accepts`、`params`、`steps` 的指纹（`sha256:<十六进制>`，`gate.mjs` 的 `contentPrint`），这几样一变（本机编辑、同步、恢复、市场更新、插件存的都算）中高风险动作就按 `changed` 再问一次，改标题、图标、快捷键不算；2026-12-22 之前的确认记录没有 `content`，第一次照常跑过时补上（D257）。同步镜像或插件存进来的动作和原来的内容不同时，直接删掉它的确认记录。`pluginSaved`（`{ <id>: true }`）记哪些动作的内容是插件存的，用户在设置里改了内容或从市场、文件重新存一次就去掉；只改标题不算（D269）。`owners`（`{ <id>: { plugin, changed } }`）记动作是哪个插件建的、建好后它自己又改过内容没有；用户改了内容、同步进来的内容不同、从市场或文件重新存一次，都改算用户的。没有这一项的（包括 2026-12-22 之前 `pluginSaved` 是 `true` 的旧数据）一律算用户的（D270）。`state.json` 和 `schedules.json` 每次保存另写一份 `.bak`；内容坏了就改名成 `<文件>.bad-<毫秒>` 留底，用备份接着走。暂时读不了（没权限、被占用）时不管有没有备份都不改名、不写回，每分钟再试一次，读到后发 `changed`：`state.json` 读不了时一个动作都不加载，快捷键、剪贴板入口、搜索项都不注册，定时计划不触发也不改动，`cancel` 以外的方法都回 `state-unreadable`；`schedules.json` 读不了时只有定时计划的操作回 `schedules-unreadable`。读到之后，这期间错过的计划按「错过补跑」处理，一分钟内刚到点的照常跑（C310）。岛开着时这两个文件被删掉或写坏，下次保存就用内存里的写回去（坏的照样改名留底）；被别的程序改过，先读回来再存，不会一直存不进去：`state.json` 以文件里的为准，再加上这次的改动；`schedules.json` 只并入新加的计划，对浮屿已知计划的修改和删除不收，丢掉时记一行日志。保存、开关、删除定时计划没存上就报错（被占用时是 `schedules-unreadable`），计划保持原样，不会自己补存；计划的运行结果没存上的，一分钟内再存一次，插件停止时也补存。

### `actions/v1`

| 方法 | 参数 → 结果 |
|---|---|
| `list()` | → `{ actions: ActionEntry[], broken }`；`ActionEntry` 是 `{ id, doc, summary, available, enabled, missingSecrets, command }`，`available` 看 `platforms`，`command` 是注册的命令 id 或 `null` |
| `get({ id })` | → `ActionEntry`；没有回 `not-found` |
| `save({ doc })` | → `ActionEntry`；同 id 覆盖。插件调用方不能带 `from`（市场插件 `updater` 只能带 `"market"`），它存的动作内容和原来不同时清掉确认记录；插件只能改自己建的动作，改用户的、别的插件的，或者 id 对应的文件读不了时，回 `not-owner`（D270） |
| `remove({ id })` | → `{ removed }`；连带删掉它的密钥、确认记录和记住的参数；插件只能删自己建的，否则回 `not-owner`，没有这个动作回 `not-found`（D270） |
| `setEnabled({ id, enabled })` | → `ActionEntry`；关掉的动作不进剪贴板、划词和快捷键，岛上和别的入口跑它回 `unavailable`，只有设置页（`surface: "settings"`）还能试运行；记在本机 `state.json` 的 `disabled`，不写进动作文件、不跟着同步（E84.4） |
| `run({ id, input?, params?, surface?, runId?, confirmed?, trace? })` | → `ActionRunResult`（75 秒）；`confirmed` 是 `true` 或 `"always"`（高风险动作勾了「以后不再问」），只认浮屿自己窗口（调用方没有 `plugin`）带的，插件带的 `confirmed` 丢掉、`surface: "settings"` 改成 `island`，要确认的照常回 `needs-confirm`，由岛上的确认框问用户；插件发起的高风险动作（会起程序）就算用户选过「以后不再问」也每次回 `needs-confirm`（`reason: "command"`）（D257）；`confirmed` 要连同确认框里的 `confirm.content` 一起带回（参数 `content`），没带、或者动作、输入、参数和展示时不一样，就当没确认、重新回 `needs-confirm`（D269）；含 `paste` 步骤（或调 `clipboard/v1.pasteText` 的 `service` 步骤）的动作，插件存的或由插件发起的先回 `needs-confirm`（`reason: "typing"`），确认过的同一份内容不再问，但插件自己带文字或参数时每次都问，用户自己存、自己跑的不问（D269）；`trace: true` 时结果多一个 `trace`：跑过的每一步 `{ step, top, type, ok, output, ms }`，没有输出的步骤 `output` 是 `null`（设置页试运行用，E84.4） |
| `cancel({ runId })` | → `{ canceled }` |
| `secrets({ id })`、`setSecret({ id, name, value })`、`removeSecret({ id, name })` | → `{ names, missing }`；`name` 必须是动作里用到的，值从不返回 |

**谁发起的由内核记（D270）。** 剪贴板（`clipboard.actions/v1`）、划词（`text-actions/v1`）、搜索（`search/v1`）和动作命令（`commands/v1.run`）跑动作时，和 `actions/v1.run` 用同一套判断：

- 标记在 `packages/plugin-base/src/host/origin.mjs`，跟着异步调用链走。浮屿自己的窗口（调用方没有 `plugin`）和 Rust 发来的全局快捷键、托盘命令、macOS 小组件按钮算用户发起；内置插件和宿主自己（如 `intents/v1` 转去跑命令）接着调下一个服务时沿用原来的标记；其他插件一调用就改成插件发起，后面不会变回来。
- 入口用 `ctx.services.startedByUser()` 读标记，参数里带的任何来源字段都不看。**没有标记的一律按插件发起**（AI 工具、网址、内置插件自己的定时器），所以会输入文字或起程序的动作要先问。用户的调用唤醒休眠插件时，它的启动（`apply`）不带标记；`ctx.setTimeout` / `ctx.setInterval` 的回调也一律不带（D270）。
- 命令视图的「转交」（`handoff`）：视图属于内置插件时沿用标记；属于其他插件时，转给谁、带什么文字是那个插件定的，按插件发起。
- 用户亲手点的、按快捷键的不多问；动作自己的定时计划只有浮屿窗口能建，也算用户发起。
- 开发者自己从源码目录加载、和内置插件跑在同一个进程里的插件，如果在用户触发的命令里直接用 `ctx.clipboardActions.run`，仍算用户发起；市场和手动安装的插件跑在别的线程或进程里，不受影响。

调用方：`setEnabled`、`setRevoked`、`setSecret`、`removeSecret`、`saveSchedule`、`removeSchedule`、`runSchedule` 只答浮屿自己的窗口，插件调回 `forbidden`（市场插件 `updater` 另可调 `setRevoked`，还能改、删任何市场动作）；插件能调 `list`、`get`、`run`、`cancel`、`secrets`、`listSchedules`，以及对自己建的动作 `save`、`remove`（`host/callers.mjs` 定谁能调，`host/ownership.mjs` 定归谁，D257、D270）。

事件：`changed`（`{ ids }`，文件或密钥变了）、`run`（`{ runId, actionId, surface, state, step?, top?, result? }`，开始每一步时 `state: "running"` 带 `step`（按执行顺序数）和 `top`（在动作自己 `steps` 里的位置），结束时带 `result`）。从剪贴板、快捷键触发的运行也发 `run`，岛上的结果卡、确认框就听它。

`ActionRunResult` 是 `{ runId, actionId, state, output, shown, ai, error }`，`state`：

- `done`：`output` 是最后一个有输出的步骤的结果，`shown` 是各 `show` 步骤替换好的 `{ text: { "zh-CN", en }, actions }`，`ai` 是 `{ local }` 或 `null`。
- `failed` / `canceled`：`error` 是 `{ step, type, code, message, data? }`，`step` 从 1 数，0 表示还没开始（如要文字却没有，`code: "no-input"`）。
- `needs-params`：多带 `params`（要问的参数，`value` 是缺省或上次的值）；带上 `params` 再调一次 `run`。
- `needs-secrets`：多带 `secrets`（缺的名字）；先 `setSecret`。
- `needs-confirm`：多带 `confirm: { risk, reason, content, sentences, commands, typed }`，`reason` 是 `first`（第一次）、`changed`（多了域名、插件或用上 AI）、`command`（高风险每次都给看命令行）、`typing`（插件要它往当前窗口输入文字），`commands` 是这次要跑的完整命令行，`typed` 是这次要输入的文字，`by`（`{ plugin, name, changed }`）只在内容出自插件、用户还没同意过时有，确认框写「这个动作是「…」建的」或「内容被「…」改过」（D270），`content` 是所展示内容（步骤、输入、参数）的指纹；带 `confirmed` 和这个 `content` 再调一次。
- 要文字的动作在这三种「还要问」的结果里带回 `input`，岛上重跑时原样交回。输入不是文字（文件、图片、JSON）时岛上交不回去，不重跑，出一张写明原因的卡（C350）；确认框的 `commands`、`typed` 里，这种输入换成步骤会收到的文字（路径、网址或 JSON）。

`code` 常见的：`timeout`、`canceled`、`turned-off`（运行中动作被删掉、关掉或撤回，`step` 是最后做完的那一步，`state` 是 `failed`，C350）、`bad-template`、`bad-input`、`no-match`、`not-found`、`too-large`、`http-status`、`redirect`、`network`、`ai-not-set`（没配 AI 或翻译插件关着）、`plugin-missing`（`command` 调的插件没在跑，`data.plugin` 是插件 id）、`unavailable`、`exit`（`run` 的程序非 0 退出，`message` 带 stderr 最后三行）、`no-folder`（`run` 的 `cwd` 不存在或不是文件夹，C350）。

### 限制

- 整个动作 60 秒；`transform`、`show`、`copy` 这类本机步骤 10 秒；`http` 缺省 10 秒（`timeoutMs` 最多 30 秒）；`command` 30 秒；`ai` 60 秒；`run` 缺省 15 秒（最多 60 秒）。到时报 `timeout`，`cancel` 立即停在当前步。
- 每步输出最多 100 万字；`http` 响应最多 1 MB，跟随最多 5 次同域名跳转（https 不跳到 http），别的域名回 `redirect`；`run` 的输出最多 1 MB。
- `accepts.match` 的正则在 `node:vm` 里跑，50 毫秒没算完就当不匹配；`transform` 的 `replace`、`extract` 1 秒。`vm` 的时限按墙上时间算，看门的是另一条线程：机器忙、进程被挂起时，正则 0.1 毫秒就算完也会报超时。所以匹配超时后再看这条线程花掉的 CPU 时间（`process.threadCpuUsage`，旧 Node 没有就用整个进程的），不到时限一半说明是被耽误的，重跑，最多 3 次；3 次都被耽误，再按 1 秒的时限跑最后一次。病态正则会一直占着 CPU，第一次超时就当不匹配。
- `run` 用 `execFile`，不经 shell，参数原样一个个交给程序；环境变量里名字含 `TOKEN`、`KEY`、`SECRET`、`PASSWORD` 的去掉；`program`、`cwd` 开头的 `~` 换成家目录。Windows 上 `.bat`、`.cmd` 只能经 shell 跑，所以回 `bad-input`。`openUrl` 在 Windows 用 `rundll32 url.dll,FileProtocolHandler`，Mac 用 `/usr/bin/open`。
- `openUrl`、`http` 替换完再取一次协议和域名，和写死的对不上就报 `bad-input`。
- 日志一行一步：`<id> step <n> <type> <ms> ms ok|failed (<code>)`，不记输入、输出、请求和密钥。没有动作在跑时没有定时器；跑完清掉 60 秒的那个。

### 入口

- **剪贴板、划词**：`surfaces` 里有 `clipboard` 或 `selection` 且要文字的动作，在宿主的 `clipboard.actions` 接缝注册 `action:<id>`（`group: "entry"`、`order: 500`），`match` 用 `accepts` 判断，打码的条目不给动作。剪贴板窗口原来只看得到窗口里注册的动作，现在经新服务 `clipboard.actions/v1`（剪贴板插件提供）在打开 `Ctrl+K` 面板时向宿主要列表、执行，第三方插件在宿主里注册的剪贴板动作也因此出现在面板里。在剪贴板运行要确认、填参数或密钥的动作时面板什么都不显示，确认框等 E84.3 接 `run` 事件。
- **快捷键**：写了 `keybinding` 或 `surfaces` 里有 `hotkey` 的动作注册成命令：要文字的是 `text:<id>`，不要的是 `run:<id>`，标题「动作：<标题>」，快捷键走插件命令那套（冲突检查、改键、设置里的快捷键表）。Rust 收到 `actions` 插件 `text:` 开头命令的快捷键时先取选中文字，**不**把焦点给岛（要粘贴回原来的应用），再把文字作为 `args.text` 交给命令；取不到时用剪贴板历史里最近一条文字。
- **统一搜索**（E84.8）：在 `search.sources` 注册来源 `actions`（`src/desktop/ui/features/actions/host/searchSource.mjs`）。目录里每个 `surfaces` 含 `search`、能在本机用、没关掉的动作一条（标题、图标、`keywords`、`keyword` 来自动作文件）；要文字、写了 `accepts.match` 的动作，输入整段对得上时也作为结果出现。运行时 `surface: "search"`，输入是触发词后面的文字或整段输入；要文字的动作先按 `accepts` 核对，没有文字或对不上时在搜索页底部说明、不跑。回「还要问」的三种结果时搜索页不收起，交给岛上的动作页（第十九节）；跑超过 8 秒时先收起，动作接着跑。细节见 [search.md](search.md) 第十一节。
- 划词动作条里的动作就是上面「剪贴板、划词」那一项：它和剪贴板共用 `clipboard.actions`，只看 `surfaces` 含 `selection` 的；E84.8 补了测试（`tests/unit/actions/actions-surfaces.test.mjs`）。岛上的 `island` 入口见第十九节（E84.3）。

### 密钥

存在 `secrets/v1` 里 `actions` 插件名下，名字是 `<动作 id 的 SHA-256 前 12 位十六进制>.<密钥名>`。系统里一个插件最多 32 个密钥，所以**所有动作加起来最多 32 个**，超了 `setSecret` 回宿主的错误。有动作缺密钥时插件设置提示「还差一步：给「<标题>」填 <名字>」（`ctx.settings.setup`），填齐后提示消失。

### 备份和同步

动作文件在宿主的数据目录里，设置备份和同步只认 `localStorage`，所以岛上维护一份镜像 `fuyu-actions`（`[{ id, doc }]`，进 `BACKUP_KEYS`，同步白名单里是 `byId`）和只在本机的 `fuyu-actions-local`（`{ seen: { <id>: <指纹> } }`）。岛启动、宿主重连、`changed` 事件和镜像被同步改写时对一次：本机文件相对 `seen` 变了，就以本机为准改镜像；镜像变了而本机没变，就把镜像里的写回文件（新的、改的 `save`，删掉的 `remove`）；读不了的文件不当成删除。写回失败的下次再试。密钥、`state.json` 都不跟着走。

## 十九、岛上的部分（E84.3 实现时定下的，2026-12-01）

代码在 `src/desktop/ui/features/actions/island/`（界面和纯逻辑 `runModel.ts`）和 `plugin/`（注册）。岛只调 `actions/v1`，不碰动作文件。

### 谁来问

- 岛上的 `island.runner/v1`（`actions.island`）听 `run` 事件。剪贴板、划词、快捷键、侧边翼按钮触发的运行回 `needs-params`、`needs-secrets`、`needs-confirm` 时，岛展开到按需打开的「动作」页（`island.page/v1`，id `actions`，不进页头）问；问完带上 `params`、`confirmed`、原样的 `input` 和原来的入口（`surface`）重跑，这一次由岛自己发起，结果也由岛显示。设置页试运行（`surface: "settings"`）的事件岛不管。
- 参数问完后如果还要确认，确认后的重跑仍带着刚填的参数，否则执行器会再问一遍。
- 密钥在岛上直接填（密码框），经 `setSecret` 存，再重跑；存不上时表单里提示，不重跑。
- 确认框三种：`first`（第一次运行）、`changed`（多了域名、插件或用上 AI）、`command`（高风险，每次显示这次的完整命令行）。只有高风险的确认框有「以后不再问」，勾了就带 `confirmed: "always"`。

### 结果和出错

- `done` 且有 `show` 步骤时出结果卡：各 `show` 的文字按界面语言取、空行隔开；按钮是各 `show` 声明过的 `copy`、`paste`、`todo` 的并集（复制经 `clipboard/v1.copyText`，粘贴经 `pasteText`，加为待办经 `todos/v1.add`，第一行作标题、多行时全文进备注）；用过 AI 的标本地还是云端。没有 `show` 的动作跑完不打扰。
- `failed` 出出错卡：第几步、什么类型、为什么（常见的 `code` 有中英文说法，别的显示执行器的原话）；`ai-not-set` 给「去设置 AI」，`plugin-missing` 给「去看插件」。`canceled` 不出卡。
- 结果卡和出错卡在收起条上是 `island.notice/v1` 横条（第一行文字和按钮，点文字展开到「动作」页看全文），完成的 9 秒、出错的 14 秒后收起，鼠标停在上面时不收。剪贴板、划词里跑完的结果由剪贴板窗口自己显示，岛上不重复。
- 跑得超过 0.6 秒时横条显示「正在运行」和第几步，带一个停止按钮（`cancel`）。

### 岛上的按钮

- 能放到岛上的动作：`available`、没被关掉、推导出的 `surfaces` 含 `island`（不要文字的动作默认就有）。
- 「动作」页列出这些动作，每行可以运行、放到侧边翼、放进面板组件。挑的结果存在本机的 `fuyu-actions-island`（`{ dock, widget }`），不进备份和同步。
- 侧边翼快捷条：`actions` 按 `dock` 注册最多 4 个 `side-dock.action/v1` 按钮（用户定，第十五节第 5 项），id `action:<动作 id>`，标题和图标取镜像 `fuyu-actions` 里的动作文件，所以侧边翼窗口不用连宿主就能画出来；点按钮时侧边翼窗口直接调 `run`（`surface: "island"`），要问的由主岛接事件来问。
- 面板组件「动作」（`island.widget/v1`，id `actions`，尺寸 `s`、`m`、`l`、`w`）：按 `widget` 的顺序放按钮，放不下的不显示；没挑时提示「选动作」，点了打开「动作」页。

## 二十、分享的细节（E84.5 实现时定下的，2026-12-01）

链接和文件的解析在 `src/desktop/tauri/src/plugin_kernel/action_link.rs`，界面在 `src/desktop/ui/features/actions/settings/`（导入确认框 `ActionImportDialog.tsx`、纯逻辑 `importOffer.ts`），生成链接和文件名在 `src/desktop/ui/features/actions/share.ts`。对外的格式和命令见 [contracts.md](../contracts.md)「动作的分享」（搜 E84.5）。

### 进来的三条路

- **链接**：`fuyu://action/install/@<用户>/<名字>` 复用 `market_link` 的名字规则；`fuyu://action/import?d=…` 由 Rust 解码（base64url → gunzip，解压最多读 64 KB + 1 字节，防压缩炸弹），只把 JSON 对象原文交给页面。格式校验仍由页面用 `checkActionText` 做，和保存时同一条路。
- **文件**：名字以 `.fuyuaction` 结尾的都认，`x (1).fuyuaction` 这样的重名下载也认；最初导出的 `.fuyu-action.json` 也还认（以 `.json` 结尾、含 `.fuyu-action`）。
- **拖进来、点「导入文件」**：设置「动作」页整页都能放，读文件前 64 KB + 1 字节，超了由校验器报「大于 64 KB」。

三条路都汇到同一个确认框。Rust 只存最近一个请求；设置窗口没开时先唤起岛、把焦点请求设成 `actions`、开设置窗口，页面加载时自己来取，开着时再靠事件 `action-import-requested` 提醒它取。

### 双击就进浮屿：`.fuyuaction`

最初导出的是 `.fuyu-action.json`，最后一段是 `.json`。Windows 资源管理器和 macOS 访达都只按最后一段认文件类型，没法只关联这一种文件而不抢走所有 JSON，当时只能把浮屿登记成 `.json` 的「打开方式」候选，双击打不进浮屿。用户因此定了单段后缀 `.fuyuaction`（2026-12-01）：

- 导出只写 `.fuyuaction`，内容和以前一样是两格缩进的动作 JSON。插件数据目录里存动作用的文件名、市场仓库里的路径不变，仍是 `.fuyu-action.json`。
- 关联写在 `tauri.conf.json` 的 `bundle.fileAssociations`：Windows 安装包注册 `.fuyuaction`（卸载时删）；Mac 的 `Info.plist` 导出 UTI `com.tixxin.fuyu.action`，遵从 `public.json`（访达的快速查看按 JSON 显示），浮屿是它的 `Owner`。`tauri.macos.conf.json` 的 `fileAssociations` 会整个替换基础配置的数组，所以 `.fuyu`、`.fuyuaction` 两条在那里各写一遍。MSIX 清单的 `fuyuaction` 关联只列 `.fuyuaction`。
- 双击时浮屿没在运行：文件路径是启动参数（Mac 是 `RunEvent::Opened`），岛起来 1.5 秒后打开设置页；已经在运行：Windows 经单实例插件把参数转给正在运行的浮屿，Mac 由系统发 `Opened` 给它。两种都汇到同一个确认框。
- 旧文件照样能导入：设置「动作」页点「导入文件」或拖进去，文件名规则两种都认；Mac 的「打开方式」里也还有浮屿（`public.json` 的 `Alternate`）。
- **Windows 上不登记 `.json`**（2026-12-27 起，D299 / issue #2517）：以前每次启动都把 `Fuyu.ActionFile` 写进 `HKCU\Software\Classes\.json\OpenWithProgids`，本意只是候选。但扩展名没有默认程序、候选又只有一个时，Windows 直接拿这个候选当关联程序，没装过 JSON 编辑器的电脑上所有 `.json` 都变成了「Fuyu Action」。现在启动时只清不写：删掉 `.json` 下自己的那个值和 `Fuyu.ActionFile` 键，别的程序的登记不动；用户自己把 `.json` 的默认程序选成浮屿的（`FileExts\.json` 的 `UserChoice` / `UserChoiceLatest`），键留到卸载时再删。通用扩展名都不要登记，`tests/scripts/build/windows-file-types.test.mjs` 核对各安装包只认领 `.fuyu` 和 `.fuyuaction`。
- 开发 lane（`pnpm tauri dev`）不写注册表，也没有安装包，在开发版里双击不会进来，只能拖。

### 导入确认和「未经审核」

- 确认框写明来源（文件名或「分享链接」），能用的动作显示「没有经过浮屿市场的审核」的提醒和「它会做什么」（`ActionSummaryPanel`，等级、句子、`run` 的命令行），同 id 已有动作时写明会替换哪一个；校验不过的只列出原因，没有「导入」按钮。焦点默认在「取消」上。
- 确认后调 `actions/v1.save({ doc, from })`。宿主在本机 `state.json` 记 `imported`，并删掉这个 id 的确认记录：导入替换了一个确认过的动作时，第一次运行会重新问。
- 列表上带 `imported` 的动作标「未经审核」；`@用户/名字` 这种市场格式的 id 从文件导入后放进单独的「导入的」分组（只读，同市场动作），不和「从市场装的」混在一起。
- 标记只在本机：动作文件跟着同步到别的电脑后不带标记（那台电脑的用户就是导入它的人）。E84.6 从市场装时应清掉这个标记。

### 导出

- 「导出文件」把动作写成两格缩进的 JSON，以 `.fuyuaction` 存进下载文件夹，文件名取标题（去掉 `\ / : * ? " < > |` 和控制字符，最多 60 个字），标题不能用时取 id 的最后一段，然后在文件管理器里选中它。
- 「复制链接」把紧凑 JSON 经浏览器的 `CompressionStream("gzip")` 压缩、base64url 编码，超过 8 KB 不给链接，提示改用文件。
