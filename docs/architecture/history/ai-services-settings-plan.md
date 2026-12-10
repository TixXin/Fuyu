# 把模型、API Key 和本机模型配置独立成「AI 服务」设置：方案

> 日期：2026-12-06。任务 [C211](/docs/tasks/0-archive/C/C211.md)，issue [#1548](https://github.com/TixXin/fuyu/issues/1548)（ShengLin1001 提）。
> 状态：**已全部落地（2026-12-07）**：用户把决定交给总管会话，「要用户定的」7 条全部按推荐定。第 1、2 步由 [C212](/docs/tasks/0-archive/C/C212.md)（#1592）实现；第 3 步方案见 [C213](/docs/tasks/0-archive/C/C213.md)（#1593），已由 [C221](/docs/tasks/0-archive/C/C221.md)（#1625）和 [C232](/docs/tasks/0-archive/C/C232.md)（#1670）落地；第 4 步已由 [E95](/docs/tasks/0-archive/E/E95.md)（#1566）完成；第 5 步已由 [C214](/docs/tasks/0-archive/C/C214.md)（#1594）完成（按用途指定翻译 / 问答与改写 / 看图模型）。下面的正文是定之前写的，行号是 2026-12-06 的。
> 依据：读代码（`src/desktop/ui/features/translation/`、`src/desktop/tauri/src/translation/`、`src/desktop/ui/windows/settings/`、`src/desktop/ui/features/plugin-kernel/`、`packages/plugin-base/`、各 AI 功能的调用处）。行号是 2026-12-06 本地 `main` 上的。没读到、没在真机上确认的地方集中写在最后一节。

## 结论

1. **建议做，用做法 A：在设置侧栏加一页常驻的「AI 服务」**，把服务商、本机模型、自定义接口地址、模型名、「这个模型能看图」、API 密钥这一组原样搬过去；翻译页只留翻译自己的三项和快捷键，另加一行「翻译用的 AI 服务」显示当前用的是哪家并能跳过去。
2. **数据一个字都不用动**。选中的服务商和模型还在 `fuyu-translation-settings` 里，密钥还在凭据 `com.tixxin.fuyu.translation` 下，命令名、服务名都不变。升级后旧设置原样可用，降回旧版也不丢。唯一新增的契约是设置窗口跳转请求多一个取值 `aiServices`。
3. **只搬页面解决不了 issue 的第二个痛点**。现在 `ai/v1` 和 `translator/v1` 都由内置的「翻译」功能提供，关掉翻译后快问、划词、截图问 AI、剪贴板改写、笔记生成标题、快捷动作的 AI 步骤全部不能用，提示是「翻译插件关着」。新页能让用户找到地方，但要让「关掉翻译不影响别的 AI 功能」，还得把服务从翻译的开关上拆下来，这是单独的一步（第 3 步），要另出方案。
4. **读代码时发现一个现有问题，和这件事直接相关**：跑在插件宿主里的调用方（快捷动作的 AI 步骤、以后的第三方插件）不传服务商时，用的不是用户在设置里选的那一家，而是写死的缺省 `deepseek`。文档写的是「用翻译设置里的服务和模型」。既然要把它叫成全岛共用的「AI 服务」，这个要一起修（第 4 步），建议另开 issue。没在真机上确认，见最后一节。
5. **单个功能覆盖默认模型：第一版不做**。服务接口早就支持调用方指定服务和模型，但现在没有任何功能存自己的一份。要做的话集中放在「AI 服务」页里按用途指定，不散到各功能的设置页；最值得先做的只有一项：「看图用哪个模型」。

分五步，前两步是这次的主体，纯前端加文案，可以合成一个 PR 也可以先后发；后三步各自单独定。

## 现状

### 界面在哪、谁画的

「设置 › 功能 › 翻译」一页，从上到下四组：

| 组（中文 / 英文） | 行 | 画它的组件 |
|---|---|---|
| 使用 / Using it | 翻译打开在（独立窗口 / 岛内页面）、打开时填入剪贴板、停稳后自动翻译 | `src/desktop/ui/features/translation/TranslationSettingsSection.tsx:88-92`，第一行由 `TranslationSettingsPage.tsx:36-48` 传进来 |
| 翻译服务 / Translation service | 服务商下拉（行标题也叫「翻译服务」）、本机模型（检测 + 选择）、自定义接口地址（只在选「自定义接口」时出现）、模型、这个模型能看图、API 密钥（保存 / 删除 / 测试） | 同一个文件 `:93-144`；本机模型那一行是 `LocalModelDetect.tsx` |
| 快问与划词 / Quick ask and selection | 岛上快问、划词动作条两个开关（切的是内置插件 `ask`、`text-actions`） | 同一个文件 `:145-148`，`AiPluginRow.tsx` |
| 快捷键 | 打开快捷翻译、翻译选中文字 | `TranslationShortcutGroup.tsx` |

要点：前三组是**同一个组件**一次画出来的，所以搬的时候要先把它拆开。页面注册在 `src/desktop/ui/features/translation/plugin/settings.tsx:60`，归属是内置插件 `translation`。

### 数据存在哪

| 内容 | 位置 | 备注 |
|---|---|---|
| 选中的服务商 `provider`、各家模型名 `models`、自定义接口地址 `customBaseUrl`、能看图的模型 `imageModels` | `localStorage` 的 `fuyu-translation-settings`（`src/desktop/ui/features/translation/storage.ts:20`） | 和翻译自己的 `shortcut`、`selectionShortcut`、`direction`、`pasteClipboardOnOpen`、`autoTranslate` 在同一个 key 里 |
| 各家的 API 密钥 | 系统凭据，服务名 `com.tixxin.fuyu.translation`，账户名是服务商 id（`src/desktop/tauri/src/translation/mod.rs:153-155`） | 每家一条；前端只能问「存没存」，读不到值 |
| 自定义接口地址的第二份 | 同一个凭据服务名，账户名 `custom-address`（`src/desktop/tauri/src/translation/address.rs:21-25`） | 设置窗口里地址停稳 400 毫秒后经命令 `save_translation_custom_address` 交给 Rust（`useTranslationSettings.ts:19-30`），因为宿主侧读不到 `localStorage` |
| 本机模型探测 | 不存。点「检测」时调命令 `detect_local_models`（`src/desktop/tauri/src/translation/local_models.rs:31-34`） | 只探本机 `127.0.0.1:11434`（Ollama）和 `:1234`（LM Studio），900 毫秒超时，不走代理，不在后台自动跑；选中一个模型后把服务商改成「自定义接口」并填好地址和模型名 |
| 备份 | `fuyu-translation-settings` 整个 key 进设置备份（`src/desktop/ui/lib/settings-backup/backup.ts` 的 `BACKUP_KEYS`） | 密钥不进备份 |
| 跨设备同步 | 按字段拆：`provider`、`models`、`customBaseUrl`、`imageModels` 是可选组 `translationProvider`（默认关，界面上叫「翻译服务与模型选择」）；`direction` 等照常同步；快捷键只留本机（`src/desktop/tauri/src/sync/settings_whitelist.json:4`） | 密钥各台单独存 |

### 谁在用 `ai/v1` 和 `translator/v1`，各自从哪读默认服务

两个服务都由内置插件 `translation` 提供（`src/desktop/ui/features/builtins.json` 里它的 `provides` 是 `["translator/v1", "ai/v1"]`），而且有两份实现：窗口里一份（`src/desktop/ui/features/translation/plugin/services.ts`），插件宿主里一份（`src/desktop/ui/features/translation/host/index.mjs`）。

| 调用方 | 调什么 | 传服务商了吗 | 跑在哪 |
|---|---|---|---|
| 翻译面板、岛上翻译小组件 | `translator.translate` | 传（把设置里选的那家显式传进去） | 窗口 |
| 岛上快问 `src/desktop/ui/features/ask/useAskConversation.ts:28,56` | `ai.status`、`ai.ask` | 不传 | 窗口 |
| 划词动作条 `src/desktop/ui/features/text-actions/useTextActionRun.ts:31,49,54` | `ai.status`、`ai.ask`、`translator.translate` | 不传 | 窗口 |
| 截图问 AI `src/desktop/ui/windows/screenshot/useScreenshotAsk.ts:57,106` | `ai.status`、`ai.ask` | 不传 | 窗口 |
| 截图识字后翻译 `src/desktop/ui/features/screenshot/useScreenshotText.ts:55` | `translator.translate` | 不传 | 窗口 |
| 笔记生成标题 `src/desktop/ui/features/todos/island/TodoIslandNotes.tsx:143,149` | `ai.status`、`ai.ask` | 不传 | 窗口 |
| 剪贴板 AI 改写 `src/desktop/ui/features/clipboard/ClipboardAiList.tsx:52` | `translator.rewrite` | 不传 | 窗口 |
| 快捷动作的 AI 步骤 `src/desktop/ui/features/actions/host/steps.mjs:136-143` | `ai.status`、`translator.rewrite` | 不传 | **宿主** |
| 截图原位翻译 `src/desktop/ui/windows/screenshot/useInPlaceTranslation.ts:21-33` | 不走服务，自己读设置、直接调命令 `translate_text` | 自己读 | 窗口 |
| 官方插件 | 没有调用这两个服务的；`ecdict` 只是注册了一个翻译引擎 | | |

三点结论：

- **没有任何功能另存一份服务商、模型、密钥或地址**。全都靠 `fuyu-translation-settings` 加凭据这一套。截图问 AI 另存的只有「同意过往哪家发图」（`fuyu-screenshot-ask-consent`），剪贴板另存的只有自定义提示词。所以「AI 服务」确实已经是事实上的全局配置，只是挂在翻译名下。
- **不传服务商时，窗口和宿主的缺省不一样**。窗口那份读 `fuyu-translation-settings` 里选的服务和模型（`plugin/services.ts:10-14`）。宿主那份什么都不填（`host/index.mjs:33-40` 的 `engineOf` 返回空对象），到 Rust 里落到 `DEFAULT_PROVIDER_ID = "deepseek"`（`src/desktop/tauri/src/translation/provider.rs:56,71-72`）。也就是说用户选了硅基流动或本机 Ollama，快捷动作的 AI 步骤仍然去找 DeepSeek 的密钥；没存就报「AI 没配好」。给插件作者的文档（`docs/plugins/services-and-slots.md:15`）写的是「用翻译设置里的服务和模型」，和代码不一致。
- **截图原位翻译绕过了服务**，所以它不认插件注册的翻译引擎，也不受翻译开关影响（后一句是推断，没确认）。和这次关系不大，记一笔。

### 关掉翻译会怎样

- **设置页**：翻译关着时侧栏不列「翻译」；从搜索或岛上的按钮进去，看到的是整页的「功能已关」占位（置灰的页头、一句说明、「启用」按钮），原来的分组一个都不渲染（`src/desktop/ui/windows/settings/SettingsWindow.tsx:55-56,173-179`、`FeatureOffPage.tsx`）。也就是关掉翻译后，填 API Key 的地方就看不到了。
- **服务**：窗口里的提供者按归属被跳过（`packages/plugin-base/src/client/window-services.mjs:35-41`），宿主里的随插件停掉，调用得到 `not-ready`。
- **各功能的表现**：快问提示「快捷翻译插件关着，快问要用它的模型」；划词动作条、截图问 AI、剪贴板改写各有一句「翻译插件关着」；笔记生成标题显示的是「请先在设置 → 翻译里配置」（没有专门的「关着」提示）；快捷动作回错误码 `ai-not-set`，英文原话是让用户「打开快捷翻译并在它的设置里选模型」。

### 设置窗口现有的几套机制

- **分类**：侧栏的分类是一张固定的表 `BUILTIN_CATEGORIES`（`src/desktop/ui/features/plugin-kernel/settingsCategories.ts:17-75`），分类 id 是从它推导出来的联合类型，表里的先后就是侧栏的先后。四个组：基础、功能、AI Agent、扩展，外加不进组的概览和关于。
- **常驻页和功能页的区别**：表里带 `feature` 的是功能页，功能关掉后不进侧栏、进去是占位页。不带 `feature`、注册时不传归属的是常驻页（通用、快捷键、本机接口等），永远在。还有一种现成的中间做法：页面常驻，内容由某个内置插件提供，插件关着时页面最上面多一张「XX 关着」的卡片带开关，下面的选项置灰（`src/desktop/ui/windows/settings/slots/builtinModuleSwitches.tsx`，「本机接口」页就是这样）。
- **搜索**：索引 `src/desktop/ui/windows/settings/searchIndex.json` 由 `pnpm settings:index` 生成：无头浏览器把每一页渲染出来，按渲染出的行标题、说明、选项采集，中英文各一份。行靠「所在页 + 标题文字」认，不靠文案 key。分类另有一串页级关键词（`src/desktop/ui/i18n/sections/settings/categories.ts` 的 `keywords`，翻译现在是「翻译服务 模型 密钥 API 语言」）。点搜索结果会切到那一页、滚到那一行并高亮。
- **搬行的副作用**：一行换了页，生成脚本会把它当成新增行，自动标「本版新增」；不想标要给那一行写 `since="off"`（`src/desktop/ui/AGENTS.md`「测试」一节）。
- **从别处跳到某页**：`openSettingsWindow(section)` 先往 `localStorage` 写一次性请求 `fuyu-settings-focus`，再开设置窗口；`section` 只认一张固定的清单（`src/desktop/ui/windows/settings/storage.ts:5,7`，里面有 `translation`）。没有通用的「跳到页内某一行」，只有少数几处用别名加页内自己监听的方式滚到某一行（邮箱、主题市场、保存路径）。
- **现在跳到翻译页的地方**：快问（`src/desktop/ui/features/ask/plugin/runners.tsx:36`）、划词动作条（`src/desktop/ui/features/text-actions/plugin/runners.tsx:29`）、截图问 AI（`src/desktop/ui/windows/screenshot/ScreenshotAskPanel.tsx:78`）、快捷动作的结果卡片（`src/desktop/ui/features/actions/island/ActionResultCard.tsx:23`）在「没配好」时的「去翻译设置」按钮，以及翻译窗口和岛上翻译页自己的设置按钮。
- **新手引导**里没有配置翻译服务或密钥的步骤，不受影响。

## 三种做法

| | A 新增常驻页「AI 服务」 | B 留在翻译页里，改名加强 | C 不搬，只加入口 |
|---|---|---|---|
| 做什么 | 侧栏多一页；服务那一组搬过去；翻译页留一行链接 | 翻译页里把「翻译服务」改名成「AI 服务（多个功能共用）」并挪到最上；页级搜索关键词补全 | 翻译页不动；用 AI 的功能的设置页各加一行「AI 服务：XX · 模型，去设置 ›」，跳到翻译页并滚到那一组；搜索关键词补全 |
| 能不能让人想到去哪配 | 能，侧栏直接看得到 | 只对已经点进翻译页的人有用 | 从各功能过去可以；侧栏上仍然看不出来 |
| 翻译关掉后还找得到吗 | 找得到（页面常驻） | 找不到，仍是占位页 | 找不到，链接落在占位页 |
| 改动量 | 中：拆一个组件、加一个分类、十来处文案和跳转、重出搜索索引、三四个回归页 | 小：改文案和顺序、重出索引 | 小到中：每个功能页加一行，加一个页内定位 |
| 契约 | 跳转请求多一个取值（只加不改） | 无 | 跳转请求多一个别名（只加不改） |
| 风险 | 搬行后搜索索引和「本版新增」要处理好；老用户去翻译页找不到密钥，靠链接行接住 | 几乎没有，但问题基本没解决 | 低；入口多了但概念还是「翻译的设置」，第三方插件的用户仍然无从猜起 |
| 以后拆服务归属（第 3 步） | 页面已经独立，接得上 | 还要再搬一次 | 还要再搬一次 |

**推荐 A**。理由：issue 的两个痛点，B 和 C 都只解决半个；A 的改动仍然只在前端和文案，数据不动，风险主要是「搬完老用户找不到」，一行链接加搜索关键词就能接住。B、C 做了以后要做 A 还得重来一遍。

## 做法 A 的细节

### 新页放哪、叫什么

- **位置：侧栏「基础」组的最后，排在「快捷键」后面**。理由：它和快捷键一样是多个功能共用的配置，不属于某一个功能；「功能」组里的页面都跟着功能开关显示和隐藏，它不该跟；「AI Agent」组是看 Claude Code 这类编程代理用的，关掉 Agent 整组消失，放进去既混淆又会跟着消失；「扩展」组是插件相关的。
- **名字：「AI 服务」/ "AI services"**。页面里有服务商、密钥、地址、模型四样，「服务」能盖住；备选「AI 模型」/ "AI models" 更口语，但容易让人以为是一张模型列表。和侧栏的「AI Agent」组只差两个字，页头的说明要写清楚区别。名字由用户定。
- **分类 id：`aiServices`**。图标从 lucide 里挑一个没被别的分类用过的（`Sparkles` 是「主题样式」的，`Bot` 是「Agent」的），例如 `BrainCircuit`，实现时定。
- **页面内容**，从上到下：
  1. 一句说明：「快捷翻译、岛上快问、划词动作条、截图问 AI、剪贴板改写、快捷动作和插件，都用这里选的服务和模型。」
  2. 「默认服务」组：服务商、本机模型、自定义接口地址、模型、这个模型能看图、API 密钥。行的顺序、控件、行为和现在完全一样，脚注仍是「密钥只保存在本机凭据管理器 / 钥匙串」。
  3. 「用到 AI 的功能」组：岛上快问、划词动作条两个开关从翻译页搬过来（它们本来就不是翻译的设置）。要不要在这里再列出截图问 AI、剪贴板改写这些并给跳转，由用户定，第一版可以只搬这两个开关。
- **页面归谁**：组件留在 `src/desktop/ui/features/translation/` 里（它依赖翻译的存储和命令，功能之间不能互相 import），由翻译的 `plugin/settings.tsx` 注册，但**注册时不传归属**，这样它是常驻页，翻译关着也在。翻译页里现有的两个分节就是这么注册的，有先例。
- **翻译关着时这一页怎么办（第 3 步做完之前）**：照「本机接口」页的现成做法，最上面多一张卡片「快捷翻译关着：AI 服务现在由快捷翻译提供，打开后这里的设置才会生效」带开关，下面的选项置灰。这样说的是实话：此时别的 AI 功能确实用不了。第 3 步做完后去掉这张卡片。

### 翻译页留下什么

- 「使用」组三行不变：翻译打开在、打开时填入剪贴板、停稳后自动翻译。
- 「使用」组后面加一行**「翻译用的 AI 服务」**：说明里显示当前用的「服务商 · 模型」，没配密钥时显示「还没配置」，右边一个「去 AI 服务设置 ›」。这一行同时用来接住搜「翻译服务」的老用户。
- 「快捷键」组不变。
- 「翻译服务」「快问与划词」两组从这一页消失。

### 数据和契约

**不改的**（所以旧数据原样可用）：

- `localStorage` 的 `fuyu-translation-settings`：key 名和全部字段都不动。新页读写的还是同一个 `useTranslationSettings`，只是换了个地方画。
- 凭据服务名 `com.tixxin.fuyu.translation`、各服务商的账户名和 `custom-address`。
- Tauri 命令：`has_translation_secret`、`save_translation_secret`、`delete_translation_secret`、`save_translation_custom_address`、`detect_local_models`、`translate_text`、`rewrite_text`、`ask_ai`、`ai_status`。
- 服务名 `ai/v1`、`translator/v1`，参数 `engine: { engine, model }`，错误码。
- 同步的可选组 id `translationProvider` 和字段清单（只改界面上显示的名字）。
- 设置备份的 key 清单。

因为没有新 key、没有改格式，**不需要迁移代码**；升级后打开新页看到的就是原来填的；降回旧版，翻译页里的设置也都还在。

**要改或新增的契约，单列**：

| 步骤 | 契约 | 性质 |
|---|---|---|
| 第 2 步 | `fuyu-settings-focus` 的 `section` 多一个取值 `aiServices`；`translation` 保留，仍然打开翻译页 | 只加不改。主窗口和设置窗口是同一版程序，不存在新值被旧窗口读到的情况 |
| 第 1 步 | 设置分类 id 多一个 `aiServices`（出现在搜索索引和「本版新增」索引里） | 只加 |
| 第 2 步 | 错误码 `translation.noKey`、`translation.noAddress` 等的中英文文案从「翻译设置」改成「AI 服务」 | code 和含义不变，只改指路的字 |
| 第 3 步（若做） | 内置插件清单里 `ai/v1`、`translator/v1` 的提供者，可能新增一个内置插件 id；给插件作者的文档里「提供者」一列 | 要单独方案 |
| 第 4 步（若做） | 把选中的服务商和模型也交给 Rust 一份：新命令或新的本机存储位置 | 新增契约 |
| 第 5 步（若做） | `fuyu-translation-settings` 加一个可选字段记各用途的覆盖 | 同 key 加字段，旧数据没有时按默认 |

### 设置搜索

- 搬过去的行在索引里换了页，重新跑 `pnpm settings:index`。这些行都写 `since="off"`，不标「本版新增」（它们不是新功能）；新页本身在发布说明里讲。
- 新页的页级关键词写全：`AI 大模型 模型 服务商 密钥 API Key DeepSeek 火山方舟 通义千问 Kimi 硅基流动 OpenAI 自定义接口 Ollama LM Studio 本机模型 本地模型 看图`，英文对应。现在搜「Ollama」只能靠「本机模型」那一行的说明命中，分数最低。
- 翻译页的页级关键词去掉「模型 密钥 API」，留「翻译服务 语言」，这样搜「翻译服务」还能到翻译页那一行链接。
- 已知的小缺口：「自定义接口地址」这一行只在选了自定义接口时才渲染，索引采集的两种状态都不是，所以它现在就不在索引里。搬完也一样，靠页级关键词「自定义接口」接住；要让这一行本身能被搜到得改采集，不在这次范围。
- 回归页 `tests/regression/settings/settings-search.tsx` 要求每页渲染出的行都在索引里，搬完不重出索引会直接挂。

### 功能关闭后的入口

- 翻译关着：侧栏照旧不列「翻译」，但「AI 服务」一直在；进去是上面说的「快捷翻译关着」卡片加置灰的选项。
- 各功能「没配好」时的按钮从「去翻译设置」改成「去 AI 服务设置」，跳 `aiServices`。
- 各功能「翻译插件关着」的提示，第 3 步之前内容不变（仍是事实），第 3 步做完后这些提示就不会再出现。
- 翻译窗口和岛上翻译页的齿轮按钮仍然去翻译页；它们「还没配置密钥」的那个入口改去「AI 服务」。

### 中英文文案

新增和改名的主要几条（实现时照 `src/desktop/ui/i18n/sections/` 的分区放，中英文同一个文件）：

| 位置 | 中文 | English |
|---|---|---|
| 分类名 | AI 服务 | AI services |
| 页面说明 | 快捷翻译、岛上快问、划词动作条、截图问 AI、剪贴板改写、快捷动作和插件，都用这里选的服务和模型。 | Quick translation, quick ask, selection actions, Ask AI on screenshots, clipboard rewrite, actions and plugins all use the service and model chosen here. |
| 组名（原「翻译服务」） | 默认服务 | Default service |
| 服务商那一行的标题（原「翻译服务」/ "Service"） | 服务商 | Provider |
| 组名（原「快问与划词」） | 用到 AI 的功能 | Features that use AI |
| 翻译页的链接行 | 翻译用的 AI 服务 | AI service for translation |
| 链接行的说明 | 现在用 {服务商} · {模型} / 还没配置 | Using {provider} · {model} / Not set up yet |
| 链接按钮 | 去 AI 服务设置 › | Open AI services › |
| 翻译关着时的卡片 | 快捷翻译关着 / AI 服务现在由快捷翻译提供，打开后这里的设置才会生效。 | Quick translation is off / AI services are provided by Quick translation for now. Turn it on for these settings to take effect. |
| 各功能的按钮（原「去翻译设置」） | 去 AI 服务设置 | Open AI services |
| 各功能的提示（原「先去『设置 → 翻译』…」） | 先去「设置 → AI 服务」… | Go to Settings → AI services first… |
| 同步的可选组名（原「翻译服务与模型选择」） | AI 服务与模型选择 | AI service and model choice |

要跟着改的现有文案和文档（由全仓搜索列出，行号没有逐条复核，实现时再搜一遍「翻译设置」「设置 → 翻译」「translation settings」）：

- `src/desktop/ui/i18n/sections/`：`ai.ts`（没配好、去设置、关着的几句）、`screenshot.ts`、`todoIsland.ts`、`errors.ts`（`translation.noKey`、`translation.noAddress` 等）、`clipboardActions.ts`、`settings/screenshot.ts`、`settings/clipboard.ts`、`settings/pluginHost.ts`、`settings/categories.ts`、`sync.ts`。
- Rust 和宿主里的英文原话：`src/desktop/tauri/src/translation/address.rs:6`（"…in the translation settings first"）、`src/desktop/ui/features/actions/host/steps.mjs:138`。改 Rust 文件要按 Rust 的验证跑，可以放到第 2 步的最后或者留到第 3 步一起。
- 文档：`docs/features/translation.md`、`ask.md`、`text-actions.md`、`screenshot.md`，`docs/privacy.md`，`docs/design/settings.md`（侧栏那一条）、`docs/design/translation.md`，`docs/plugins/services-and-slots.md`、`docs/architecture/plugins/v3-services.md`、`docs/architecture/plugins/actions.md`。
- 给第三方的包：`packages/plugin-services/src/services/ai.d.mts` 的注释（"Settings > Translation"）、`packages/create-plugin/template/AGENTS.md`、`packages/plugin-market/src/actions/sentences.mjs`（有测试断言这句话）。这几处随 npm 包发布，改了要不要单独发版见最后一节。
- 官方插件 `plugins/v3/official/ecdict` 的说明里提到去翻译设置选引擎的几句。

## 是否允许单个功能覆盖默认模型

**建议第一版不做，作为第 5 步单独定。**

- 接口上早就可以：`ai/v1` 和 `translator/v1` 的每个方法都收 `engine: { engine, model }`，翻译面板自己就是这么传的。缺的只是「存在哪、在哪设」。
- 真实的需求大概三种：翻译想用便宜快的模型、问答想用强的；截图问 AI 要能看图的模型，而默认模型不能看图；翻译用本机模型、问答用云端。第二种最具体，现在的处理是不能看图就只发识别出的文字。
- 如果做，建议：
  - **集中放在「AI 服务」页里一个「按用途指定」组**，不散到各功能的设置页。用途只分少数几个（翻译、问答与改写、看图），不按功能逐个列。
  - 存在 `fuyu-translation-settings` 里加一个可选字段（例如 `overrides: { translate?, ask?, vision? }`，每项 `{ provider, model }`），旧数据没有就全用默认，不用迁移。
  - 只能选已经存了密钥的服务商。
- 两个限制要先讲清楚：自定义接口只有一个地址，所以「本机 Ollama 做翻译、另一个自定义云端做问答」做不到，除非把自定义接口改成可以配多个，那是更大的改动；宿主里读不到这个设置，覆盖对快捷动作和第三方插件不生效，除非先做第 4 步。
- 所以顺序上它排在第 4 步后面。只想做一小项的话，做「看图用哪个模型」。

## 分几步、动哪些文件

### 第 1 步：新页，搬界面（可以单独发）

纯前端，数据不动。

- `src/desktop/ui/features/plugin-kernel/settingsCategories.ts`：分类表加 `aiServices`（基础组，快捷键后）。
- `src/desktop/ui/features/translation/TranslationSettingsSection.tsx`：拆成「使用」一组和「AI 服务」两组各一个组件（搬迁和改写按仓库规则分开提交）。
- 新增 `src/desktop/ui/features/translation/AiServicesSettingsPage.tsx`（页面）和翻译页那一行链接；`TranslationSettingsPage.tsx`、`plugin/settings.tsx` 跟着改。
- `src/desktop/ui/i18n/sections/settings/categories.ts`（分类名、关键词）、`translator.ts`、`settings/translation.ts`。
- 生成产物：`src/desktop/ui/windows/settings/searchIndex.json`、`whatsNewIndex.json`（`pnpm settings:index`）。
- 测试：`tests/regression/settings/settings-sidebar.tsx`（侧栏顺序写死了）、`settings.tsx`、`settings-search.tsx`、`settings-feature-off.tsx`（加一条：翻译关着时「AI 服务」页还在、卡片可以就地打开）、`tests/unit/settings/settings-search.test.mjs`。
- 文档：`docs/design/settings.md`、`docs/design/translation.md`、`docs/features/translation.md`。
- 推前验证：`pnpm check`、`pnpm build`、`pnpm test:regression`。
- 单独发出去时的状态：各功能的「去翻译设置」按钮还落在翻译页，页上有链接行，多点一下，能用。

### 第 2 步：跳转和文案（可以单独发，要在第 1 步之后）

- `src/desktop/ui/windows/settings/storage.ts`：跳转清单加 `aiServices`；`docs/architecture/contracts.md` 的 `fuyu-settings-focus` 那一行同步改。
- 跳转处：`src/desktop/ui/features/ask/plugin/runners.tsx`、`src/desktop/ui/features/text-actions/plugin/runners.tsx`、`src/desktop/ui/windows/screenshot/ScreenshotAskPanel.tsx`、`src/desktop/ui/features/actions/island/ActionResultCard.tsx`、翻译窗口和岛上翻译页里「配置密钥」的入口。
- 上一节列的 i18n 文案、功能文档、给插件作者的文档、官方插件说明。
- 回归页 `ask-panel.tsx`、`text-actions.tsx`、`screenshot-ask.tsx` 现在不检查跳到哪一页，顺手加上。
- 改到 `address.rs`、`steps.mjs` 里的英文原话时按 Rust / 宿主的验证跑。

第 1、2 步建议合成一个任务、两到三个提交，一起发；想先看效果也可以只发第 1 步。

### 第 3 步：让 AI 服务不跟着翻译的开关停（单独定，要另出方案）

这是 issue 第二个痛点的另一半。方向是把「提供服务」和「翻译的窗口、快捷键、岛上页面」拆成两个内置插件：翻译可关，服务常驻。清单里已经有不可关的种类（`kind: "essential"`，现在只有 `updater` 用）。要想清楚的：

- `translator/v1` 的 `rewrite` 被剪贴板改写和快捷动作用着，`translate` 被划词和截图用着，所以两个服务要一起搬，不能只搬 `ai/v1`。
- 现在「关掉翻译后，别的插件可以接管 `translator/v1`」是有测试保证的行为（`tests/unit/tools/translation-host.test.mjs`）；服务常驻以后第三方怎么替换翻译服务，要重新定。
- Rust 模块 `src/desktop/tauri/src/translation/` 里服务商、请求、问答和翻译窗口、热键混在一个模块，目录要不要跟着拆。
- 做完后「AI 服务」页的归属改到新插件，页面上「快捷翻译关着」的卡片去掉，各功能里「翻译插件关着」的提示删掉。

涉及插件平台的清单和对外文档，动手前要按插件平台的流程看一遍（开工先读 `docs/architecture/plugins/v3-progress.md`）。

### 第 4 步：宿主里的缺省服务跟用户选的一致（单独定，建议另开 issue）

把选中的服务商和模型像自定义地址那样交给 Rust 一份，宿主调用不传 `engine` 时用它，不再落到写死的 `deepseek`。新增一个命令或一个本机存储位置，属于新增契约。「这个模型能看图」在宿主里恒为否，也可以一起修。先在真机上确认问题存在再做。

### 第 5 步：按用途覆盖默认模型（单独定）

见上一节。排在第 4 步后面。

## 要用户定的

1. 做不做，选 A、B 还是 C。推荐 A。
2. 新页的名字：「AI 服务」还是「AI 模型」。推荐「AI 服务」。
3. 新页放在侧栏哪一组。推荐「基础」组，排在「快捷键」后面。
4. 「岛上快问」「划词动作条」两个开关要不要跟着搬到新页。推荐搬。
5. 第 3 步（关掉翻译不影响别的 AI 功能）要不要立项出方案。推荐要，否则新页在翻译关着时只能置灰。
6. 第 4 步（宿主里用错服务商）要不要另开 issue 修。推荐要，先实测确认。
7. 单个功能覆盖默认模型：第一版不做，以后集中放在「AI 服务」页里。同意吗。

## 没读到、没确认的

- **宿主侧缺省落到 `deepseek`** 是顺着代码读出来的（`host/index.mjs` 的 `engineOf`、`provider.rs` 的 `find_provider`），没有在真岛上跑一个不传服务商的快捷动作 AI 步骤来验证，也没找到别处把选中的服务商同步给宿主的代码。
- **截图原位翻译在翻译关着时还能不能用**：它直接调命令，Rust 命令里没看到检查翻译开关的代码，推断能用，没实测。
- **翻译关着时密钥相关的命令**（保存、删除、检测本机模型）是普通 Tauri 命令，推断不受开关影响；但页面上的服务商下拉靠 `translator/v1` 的 `engines()` 取列表，关着时会报 `not-ready`。所以第 3 步之前新页在翻译关着时置灰，而不是试着让它半可用。没实测。
- **设置搜索里服务商下拉的各个选项为什么没进索引**：推断是下拉用的自绘控件、采集抓不到，没去读采集和控件的代码确认。
- **「要跟着改的文案和文档」清单**来自全仓搜索，行号没有逐条复核，可能有漏的；实现时要重新搜。
- **给第三方的 npm 包**（`@fuyu/plugin-services` 的注释、`create-fuyu-plugin` 的模板）改了文字后要不要单独发版，没查发版规则（`docs/architecture/plugins/sdk-release.md`）。
- **第 3 步的可行性**只看到清单里有 `essential` 这个种类，没读它在宿主和开关表里的完整处理，也没读插件平台对「内置服务换提供者」有没有约定；所以第 3 步只给了方向，没有给做法。
- **托盘菜单等 Rust 侧写跳转请求的地方**（`src/desktop/tauri/src/tray_menu/mod.rs:130-139`）传哪些取值没有逐个看；第 2 步只加取值不改旧值，不影响它们。
- 没有在真岛上点过现在的翻译设置页，界面的描述来自代码和文案。
- macOS 和 Windows 两端这一页没有平台差别的代码（除了密钥脚注的措辞），没单独核对两端的搜索索引是否一致。
