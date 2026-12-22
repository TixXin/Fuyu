# 快捷翻译

内置插件 `translation`（默认开启；设置 → 概览里开关，关掉时独立翻译窗口、岛内翻译页、翻译小组件与快捷翻译全局快捷键一并撤除；底层 `ai/v1`、`translator/v1` 服务与 `translator.engines` 接缝由常驻内置插件 `ai-services` 提供，不受快捷翻译开关影响）。支持独立窗口与岛内页面两种打开位置、选中文字快捷翻译、剪贴板 AI 改写，以及通过插件注册外部翻译引擎。

## 打开方式与快捷键

- **打开位置**（设置 → 翻译 → 翻译打开在）：
  - **岛内页面**（新装默认，`translationTarget: "island"`）：展开主岛并切到「翻译」页（`Alt+数字` 也可切换），不弹独立窗口。
  - **独立窗口**：点岛顶栏翻译按钮、托盘菜单「翻译」或按快捷键时弹出 `translation` 窗口；收起时隐藏，空闲 10 分钟后自动销毁。旧设置里没有这一项时按独立窗口读。
- **全局快捷键**（设置 → 翻译 → 快捷键，或 设置 → 快捷键 → 快捷翻译）：
  - **打开快捷翻译**：默认 `Ctrl+Shift+F`（macOS 显示 `⌃⇧F`）。
  - **翻译选中文字**：默认 `Ctrl+Alt+T`（macOS 显示 `⌃⌥T`）。在其他窗口选中文字后按下，临时复制选中内容、还原剪贴板（不记入剪贴板历史），在岛收起条上显示单行译文 8 秒，点击可带入翻译窗口或岛内翻译页；未选中文字时翻译当前剪贴板文本。前台是终端时先用无障碍接口读选中的文字，读不到才按终端自己的复制键（`Ctrl+Insert` 或 `Ctrl+Shift+C`），不发 `Ctrl+C`，免得中断正在跑的命令；没选中就提示没有可翻译的文字，不翻译剪贴板（名单在 `src/desktop/tauri/src/translation/selection_target.rs`）。前台窗口以管理员身份运行、浮屿不是时，Windows 不让浮屿读，岛上直接说明读不到，也不翻译剪贴板。复制键只发给按快捷键时的那个窗口：存剪贴板期间切到了别的窗口就不发；上一次还没取完时，再按不排队，直接忽略。剪贴板里的内容存不全时（原程序生成得太慢、整个过程超过 0.8 秒，或者是 Outlook 里复制的邮件、邮件附件、压缩包里的文件这类只有清单、没有真实文件的内容，带着文字也算；浏览器里复制的链接除外）不发复制键，免得弄丢；窗口没变就改用无障碍接口再读一次，读不到时岛上说明没有取。单个格式读不出来不算；文字等主要内容已经存好、只剩嵌入对象这类附加格式超时的，也照常取。前台是密码管理器或系统登录、授权窗口时（名单同插件取选中文字，在 `pointer_grants.rs`）不读也不发复制键，按没选中处理；复制到的内容带隐私标记时不用它，照常还原原内容，也不翻译原来的剪贴板。还原前核对剪贴板：别的程序放进来的、被清空的，或者这期间自己新复制的内容，都不会被盖掉；前两种按没选中处理，也不翻译原来的剪贴板；剪贴板被占用时先给出结果，后台再试 1.5 秒。程序响应慢、0.45 秒内没复制出来时先按没选中处理，后台再等 1.75 秒：晚到的内容确定是那个程序放的、期间也没有按键或点鼠标，就换回原内容，不记入剪贴板历史；分不清就不动。0.45 秒时剪贴板刚被清空、内容还没放进来的，也这样接着等，等不到就让它空着；这时又按一次，原内容马上交给新的一次。原内容带隐私标记（多半来自密码管理器）时，期间只要看到剪贴板被清空就不再还原，也不接着等。没等到结果又按了一次的，换回后继续等到时限，两次的结果都不会盖掉原内容。
  - **单条置空关闭**（C110，#815）：每条快捷键录制按钮旁提供清除按钮（`×`），清空后保存为空字符串 `""` 并立即释放该系统全局热键，重启或切换开关后保持关闭，不回退默认值；点击「恢复默认」可重新绑回默认组合键。两条快捷键可各自独立关闭，仍可通过岛顶栏按钮或托盘打开翻译。

## 翻译服务与凭据

服务商、模型、密钥和本机模型的设置在「设置 › AI 服务」（2026-12-07 起，C212，#1548；以前在「设置 › 翻译」的「翻译服务」组）。这一页归内置插件 `ai-services`（C221 / C232，#1593），常驻侧栏且与快捷翻译开关解耦：关掉快捷翻译后，「AI 服务」页照常可编辑、测试连接，岛上快问、划词动作条、截图问 AI、剪贴板 AI 改写、快捷动作 AI 步骤和插件翻译引擎均继续可用。翻译页只留打开位置、打开时填入剪贴板、停稳后自动翻译和快捷键，另有一行「翻译用的 AI 服务」显示当前服务商和模型并跳到「AI 服务」。数据没有搬：仍是 `fuyu-translation-settings` 和凭据 `com.tixxin.fuyu.translation`。

- **内置服务**（OpenAI 兼容 Chat Completions）：硅基流动（默认）、DeepSeek（默认模型 `deepseek-flash`）、火山方舟、通义千问、Kimi、OpenAI、自定义（`custom`）。
- **密钥存储**：API 密钥保存在系统凭据库（Windows 凭据管理器 / macOS 钥匙串，服务名 `com.tixxin.fuyu.translation`，按提供商 ID 分条目），不进 `localStorage`、设置文件或备份，也不会返回给前端或插件。
- **自定义接口（`custom`）**：
  - 接口地址存在 `fuyu-translation-settings.customBaseUrl`，并由窗口同步写入凭据条目 `custom-address`，供宿主侧 `translator/v1` 调用（不接受调用方临时传入地址，防止将密钥发往未授权端点）。自定义接口的密钥只发往保存密钥时那个地址的来源（协议、主机、端口）；地址被同步、配置包或手动改到别的来源后，不发请求，提示重新填一次密钥（D257）；没有记过地址的旧密钥认第一次用到的地址，本机地址也算，本机地址之间随便换都不用重填（D269）。
  - 远端地址必须使用 `https://`，且不得包含用户名密码或查询参数，调用前要求已保存 API 密钥。
  - **本机回环免密钥**（C110，#815）：当自定义接口地址的主机为本机回环（`localhost`、`127.0.0.1`、`[::1]`，支持 `http://` 或 `https://`，如本机 Ollama `http://localhost:11434/v1` 或 MTranServer）时，无需保存 API 密钥即可直接用于快捷翻译、划词翻译、自动翻译与改写，未保存密钥时请求不附带 `Authorization` 头；若本机服务开启了鉴权并保存了密钥，仍照常附带 `Bearer` 头。
- **检测本机模型**（C191.1）：设置 → AI 服务 →「本机模型」点「检测」，探测本机的 Ollama（`11434`）和 LM Studio（`1234`），列出能聊天的模型；选一个就改用「自定义」服务并填好地址（`http://127.0.0.1:<端口>/v1`）和模型名。不随安装包带模型。
- **插件扩展引擎**（E36.4.2）：插件可通过 `ctx.translatorEngines.register(spec)` 注册自定义翻译/改写引擎（如离线词典或免配翻译插件），自动出现在「AI 服务」页的服务商下拉列表中。

## AI 问答（阶段 3 的地基）

快问、划词动作条、截图问 AI（C191.2–C191.4）共用「设置 › AI 服务」里的服务、模型和密钥，不另开一套配置：

- 原生命令 `ask_ai`：多轮对话（`user` / `assistant`），`user` 可带 PNG、JPEG、WebP 图片（data URL，要模型本身支持看图），逐字返回，回答带 `local`（请求是否发往本机）。条数、字数、图片数和大小有上限，超时按「连上 10 秒、两次收到数据间隔 30 秒、整次 5 分钟」算。
- 别的功能和插件经服务 `ai/v1` 的 `ask` 调用（由内置插件 `ai-services` 提供，和 `translator/v1` 分开，替换翻译服务的插件只需声明 `replaces: ["translator/v1"]`，不影响 `ai/v1`）；插件注册的翻译引擎不支持问答。`ai/v1` 的 `status`（命令 `ai_status`）不发请求，只说配没配好、是不是本机，快问用它在发问前决定显示「本地 / 云端」还是「去 AI 服务设置」。
- 「AI 服务」页「用到 AI 的功能」分组里的「岛上快问」开关切的是内置插件 `ask`（见 [ask.md](ask.md)），「划词动作条」开关切的是内置插件 `text-actions`（见 [text-actions.md](text-actions.md)，和这里的「翻译选中文字」快捷键分开）。
- 「思考深度」（#1580，C218 起按「服务 + 模型」分开记在 `fuyu-translation-settings.reasoningEfforts`，旧的全局值升级时迁成当时那个服务和模型的）：默认不发；选了别的值时，快捷翻译、窗口里的 `ai/v1` / `translator/v1`、截图原位翻译按实际用的服务和模型带上 `reasoning_effort`。不认识这个参数的接口会报错，「测试连接」失败而这次带了参数时，错误后面提示调回「默认（不发送）」。
- 模型下面的「这个模型能看图」（C191.4，默认不勾）按「服务 + 模型」记在 `fuyu-translation-settings.imageModels`，经 `ai/v1.status` 的 `images` 告诉调用方；目前只有截图问 AI 用它决定发截图还是只发识别出的文字（见 [screenshot.md](screenshot.md)「截图问 AI」）。
- 「按用途指定」（C214，#1594）：在「设置 › AI 服务 › 按用途指定」可分别为「翻译」「问答与改写」「看图」覆盖默认服务和模型（默认全部跟随上方默认服务，老用户行为不变）；仅列出已保存密钥（或本机回环地址）的服务商，其中「翻译」也包含已安装的插件翻译引擎，「看图」只列已勾「这个模型能看图」的已配置模型；自定义接口共用同一个地址。配置存在 `fuyu-translation-settings.overrides`（可选字段，旧数据免迁，纳入跨设备同步 `translationProvider` 可选组），窗口与插件宿主两侧均生效。
- 这一层不存对话、不开任何默认功能，不调用时不占资源。字段和错误码见 [contracts.md](../architecture/contracts.md)「其他」里 C191.1 那条。

## 数据与实现

| 部分 | 位置 |
|---|---|
| 原生命令、凭据、`translator.*` 宿主方法 | `src/desktop/tauri/src/translation/mod.rs`、`address.rs`、`provider.rs`、`request.rs`、`rewrite.rs`、`ask.rs`、`local_models.rs`、`stream.rs` |
| 全局快捷键与后台窗口生命周期 | `src/desktop/tauri/src/translation/background.rs`、`hotkey.rs`（Windows）、`hotkey_macos.rs`（macOS） |
| 宿主插件与引擎注册表 | `src/desktop/ui/features/ai-services/host/index.mjs`、`src/desktop/ui/utils/aiEngines.mjs`、`src/desktop/ui/utils/aiErrors.mjs` |
| 前端 AI 服务设置、窗口服务与共用存储 | `src/desktop/ui/features/ai-services/`、`src/desktop/ui/lib/ai-services/` |
| 前端快捷翻译设置、面板、独立窗口与接线 | `src/desktop/ui/features/translation/`、`src/desktop/ui/windows/translation/TranslationWindow.tsx` |
| 单元测试 | `src/desktop/tauri/src/translation/tests.rs`、`tests/unit/tools/translation.test.mjs`、`tests/unit/tools/translation-host.test.mjs`、`tests/unit/tools/ai-services-host.test.mjs` |
