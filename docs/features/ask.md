# 岛上快问

按一个快捷键在岛上问 AI，回答逐字显示，可以接着追问，答完一键存为待办、追加到今天的笔记或复制。路线图阶段 3 的 3.1 和 3.4（语音交给 AI），任务 C191.2（#1336）。

## 用法

1. 设置 → AI 服务 →「用到 AI 的功能」里打开「岛上快问」（**默认关**）。默认用同一页「默认服务」里配置的服务、模型和密钥（也可在「按用途指定 › 问答与改写」单独指定模型，或点「本机模型 › 检测」改用这台电脑上的 Ollama / LM Studio）。
2. 按 `Alt+Shift+A`（Mac 上是 Option+Shift+A）：岛展开到「快问」页，光标在输入条里。再按一次收起。快捷键在设置 → 快捷键里改，和其他快捷键一起做冲突检查。
   从划词动作条带来的选文放进输入条，可以接着补问题。选文超过 12000 字时单独放在输入条下面，写明只带前多少字（问题占掉的字数从里面扣），输入条空着写问题；点 × 不带它。
3. 输入问题回车，回答逐字出现在下面；输入条变成「接着问」，追问时会带上前面答完的几轮。
4. 最后一轮回答下面三个按钮：存为待办（回答第一行做标题，全文进备注，最多 1000 字）、存为今日笔记（问题和回答追加到今天的每日笔记）、复制。
5. 离线语音（设置 → 语音输入）开着且模型已下载时，输入条有麦克风：点一下开始说，再点一下结束，识别出的文字直接作为问题发出；输入条里已经有字时，接在后面合成一个问题。这次录音只送回快问，不弹语音输入自己的草稿。
   回答到一半出错（断网、限流、达到服务的输出上限）时，已经出来的内容留着，下面写明原因；接着问时它还在对话里，但不发给模型。
6. 输入条有字时 Esc 先清空，没字时 Esc 收起岛；「重新开始」清掉这次对话。

## 本地还是云端

输入条左边的标识说明这次会发到哪里：「本地」是请求发往本机回环地址（Ollama、LM Studio 等），问题不离开这台电脑；「云端」是发给「设置 › AI 服务」里的云端服务。没配好模型（缺密钥或地址）时不显示标识，直接给出「去 AI 服务设置」的引导，什么也不发。标识组件 `src/desktop/ui/components/ai-source/AiSourceBadge.tsx` 由快问、划词动作条（C191.3）、截图问 AI（C191.4）共用。

## 不做的事

- 不存对话历史：收起岛就清空，下次打开是新的对话；还没答完的请求这时也停掉（改前面的问题重发时一样），不在后台接着答。
- 不做屏幕感知、长期记忆，模型不自己调用浮屿的功能；存待办、存笔记都是用户点按钮。
- 回答过长时在岛内限高滚动，岛不跟着变高。
- 对话太长时，最早的几轮不发给模型（最多带 19 轮、1.6 万字），输入条下面会提示。

## 数据与实现

| 部分 | 位置 |
|---|---|
| 内置插件 `ask`（`defaultOff`）：命令 `open`、服务 `ask/v1` | `src/desktop/ui/features/ask/host/index.mjs`、`packages/plugin-services/src/services/ask.mjs` |
| 岛上的快问页（`onDemand`，不进页头和 Alt+数字） | `src/desktop/ui/features/ask/AskPanel.tsx`、`AskTurnView.tsx`、`plugin/` |
| 拼对话、裁剪、出错归类、待办标题 | `src/desktop/ui/features/ask/conversation.ts` |
| 问答本身、是否配好和是否本机 | 服务 `ai/v1` 的 `ask` / `status`（内置插件 `ai-services` 提供，关闭快捷翻译不影响快问，见 [translation.md](translation.md)「AI 问答」） |
| 语音：录音带用途 `ask` | `src/desktop/tauri/crates/fuyu-kernel/src/voice_input/session.rs`（`Purpose`）、`src/desktop/ui/features/ask/useAskVoice.ts` |
| 设置里的开关 | `src/desktop/ui/features/ai-services/AiPluginRow.tsx`（切内置插件 `ask` 的开关） |
| 按快捷键时先给岛焦点 | `src/desktop/tauri/src/plugin_kernel/keybindings.rs` 的 `FOCUSES_ISLAND` |

不加 localStorage key。字段和契约见 [contracts.md](../architecture/contracts.md)「其他」里 C191.2 那条。
