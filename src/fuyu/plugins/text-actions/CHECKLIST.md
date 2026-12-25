# 行为清单

来源：`docs/architecture/rust-rewrite/features/capture-ai.md`（「text-actions：划词」与附表）、`docs/architecture/rust-rewrite/capture-ai-media.md`（「七、快问和 AI 服务」）、`docs/architecture/rust-rewrite/productivity.md`（划词条条目）。

## 行为

- [x] 入口命令 `open`（`Alt+Shift+S`）：声明 `takes_selection = true`、`opens_island = true`，由主程序先取选中文字再展开岛并交给本页（有测试）
- [x] 合并 `@fuyu/selection-ask` 入口命令 `explain`（`Ctrl+Alt+D`）：先取选中文字再展开岛，直接执行解释（有测试）
- [x] 设置项 `defaultAction`（「按下划词快捷键后」）：支持先选动作（默认）、直接翻译、直接解释、直接总结、直接改写；`Ctrl+Alt+D` 始终直接解释（有测试）
- [x] 区分五种取字结果：`Text`（含截断标记 `cut`）、`Nothing`、`Elevated`、`Unsaved`、`Busy`（忽略不覆盖已有内容）（有测试）
- [x] 动作列表顺序为：翻译、解释、总结、改写、存为待办、搜索；按 `translator/v1`、`ai/v1`、`commands/v1` 状态动态显示或隐藏（有测试）
- [x] 前 9 个动作支持数字键 1–9 触发（通过 `List::digits(0)`，有测试）
- [x] AI 动作（解释、总结、改写）使用与界面语言一致的系统提示词，单轮发送选文，上限 12,000 字，超出安全截断（不从 emoji 或旗帜中间切断）并提示（有测试）
- [x] 自由提问（合并自 `@fuyu/selection-ask`）：可就当前选文输入自定义问题（≤ 500 字）并回车或点击发送，发完清空输入框，超长保留输入并提示（有测试）
- [x] 翻译走 `translator/v1`（`auto` 方向），结果为纯文本且不显示本地/云端标识；超 5,000 字和各类失败给出清晰提示（有测试）
- [x] AI 动作和自由提问走 `ai/v1` 流式接收（`each::<Piece>` 逐块处理），Markdown 显示，标出本地/云端来源（有测试）
- [x] 未配置 AI 服务时隐藏解释/总结/改写并给出「去 AI 服务设置」引导；缺密钥/地址/模型报错时结果卡片也给设置入口（`island/v1::settings("@fuyu/ai-services")`，有测试）
- [x] 请求中显示处理中状态与停止按钮，通过 `island/v1::hold` 避免移出误收起；流式中断保留已收到的内容并说明原因（有测试）
- [x] 没人要的回答立刻取消：切换动作、换选文、清空结果、点停止、页面隐藏时立即中止在途请求（有测试）
- [x] 复制结果到系统剪贴板（`clipboard/v1`），提示已复制；换新结果或新动作时「已复制」状态复位（有测试）
- [x] 存为待办（`todos/v1`）：首行非空行作标题（≤ 120 字，超长末尾加 `…`），多行或标题被截断时全文作备注（≤ 1,000 字）；清空结果并提示；待办关闭时说明原因（有测试）
- [x] 搜索（`search/v1`）：折叠空白为单空格并裁至 500 字后打开统一搜索（有测试）
- [x] 选中的原文、自己问的问题和 AI 的回答只留在内存里，不写进插件状态；插件闲置停掉或出错重开后还在，停用插件或退出浮屿后页面是空的（有测试）
- [x] 中英文案键一致，支持窄窗口、空状态、错误状态，大段选文截断且界面树低于 256 KB 字节上限（有测试）

## 缺能力暂未做（不改 `sdk/`、`app/`，不造假接口）

- [ ] 「问 AI」动作（带着选文交接给快问）：`sdk/contracts/` 尚无 `ask/v1` 契约
- [ ] 提供 `text-actions/v1` 服务（供其他插件打开划词页或查询/执行划词动作）：`sdk/contracts/` 尚无 `text-actions/v1` 契约
- [ ] 公共接入点 `text.action/v1`（供第三方插件注册划词与剪贴板共用动作）：`sdk/contracts/` 尚无 `text.action/v1` 契约
- [ ] 旧插件 id `@fuyu/selection-ask` 别名映射：归主程序 `app/` 插件别名机制，当前清单无 `aliases` 字段
- [ ] 有结果时按 Esc 先清结果再收起岛：当前 `fuyu-view` 无页面级 Esc 拦截能力，页面以「清除」按钮替代
- [ ] 取选中文字底层流程（剪贴板恢复、UI Automation、密码框屏蔽、`selection_tests.rs` 49 条）：归主程序 `selection/v1` 系统能力

## 旧代码的修复

- [x] `20b3fba61`（text-actions）：没人要的回答立刻断开（收起、改问题、清结果）（有测试）
- [x] `c28be281f`（text-actions）：答到一半断线保留已到达内容并说明未答完（有测试）
- [x] `ae8e4b314`（text-actions / ask）：文字过长提示与安全截断，含 `f0403a650` 不从 emoji/旗帜中间切断（有测试）
- [x] `3fbcc3e7d`（text-actions / translation）：剪贴板存不全时显示未取原因，不说没选中（有测试）
- [x] `6fac592b3`（text-actions）：数字键按住不放只执行一次（已加条目；新版由主程序 `List::digits` 处理）
- [x] `1508b860c`（selection-ask）：出新回答时「已复制」复位（有测试）
- [x] `e59f546eb`（selection-ask）：空闲挂起后保留选文、回答和没发出去的问题：交给主程序只留在内存里，不写盘；正在生成的那条不留（有测试）
- [x] `c30cd0d1c`（selection-ask）：读选中文字并问 AI（有测试）
- [x] `084b69a36`（selection-ask）：旧版 Node 宿主兼容导出（新版没这回事）
- [x] `af4fcd3ba`（selection-ask）：旧版官方插件构建目录清理（新版没这回事）
- [x] `95a5233ed`（selection-ask）：旧版引擎版本约束 `>=0.3.18-beta.1`（新版没这回事）

## 大小

- [x] `plugin.wasm` ≤ 600 KB：实测 `522,160` 字节（约 509.9 KB）

## 真机

- [ ] 真机：在编辑器、浏览器里选中文字分别按 `Alt+Shift+S` 和 `Ctrl+Alt+D`，确认先取字后展开岛
- [ ] 真机：按数字键 1–9 触发动作，确认按住不重复执行
- [ ] 真机：在管理员窗口与剪贴板含特殊格式时触发快捷键，确认提示准确
