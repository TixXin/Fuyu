# 更新记录 · Changelog

## 1.0.4

- 修复不少变形词查到错误原形的问题，例如 `using` 查成 us、`died` 查成 di、`hoped` 查成 hop。
- 从网页或文档里复制的弯撇号（`don’t`）也能查到了。

- Fixed many inflected words leading to the wrong base word, such as `using` to us, `died` to di and `hoped` to hop.
- Words copied with a curly apostrophe (`don’t`) are now found.

## 1.0.3

- 改为按需激活并在闲置 15 分钟后休眠（`activation: ["extends:translator/v1"]`、`idleUnload: "15m"`）：首次调用翻译引擎时加载词库索引，闲置后自动释放内存。
- 需要浮屿 0.3.18-beta.1 或更新的版本，更早的浮屿继续用上一版。

- Switched to on-demand activation with 15-minute idle unload (`activation: ["extends:translator/v1"]`, `idleUnload: "15m"`): loads the offline dictionary index on first translation lookup and frees memory after 15 minutes idle.
- Needs Fuyu 0.3.18-beta.1 or later; older Fuyu stays on the previous version.

## 1.0.2

浮屿把服务商和密钥的设置搬到了「设置 → AI 服务」，说明和提示跟着改。

- 查不到词、输入整句时的提示，改成去「设置 → AI 服务」的服务商里换用大模型或在线翻译服务；旧版浮屿仍在「设置 → 翻译」，提示里一起写上。
- 说明里「在哪里选」改成同样的位置。
- 查词功能和词库没有变化。

Fuyu moved the provider and key settings to Settings → AI services, so the help text follows.

- The hints for a word that isn't found or a whole sentence now point to Provider in Settings → AI services to switch to an LLM or online service; older versions of Fuyu still have it in Settings → Translation, and the hints say so.
- The README points to the same place.
- Lookups and the word list are unchanged.

## 1.0.1

改名「离线词典」，说明改成一句话讲用处。

- 插件名和翻译服务里的名字从「ECDICT 离线词典」改成「离线词典」；ECDICT 是词库的名字，写在说明和致谢里。
- 插件说明改成一句话讲能做什么，主分类改为「工具」。
- 查词功能和词库没有变化。
- 图标换成和浮屿设置一致的风格：浅底色加同色线条。
- 市场页补上截图：在快捷翻译里查单词、变形词还原和中文反查。
- 补了搜索关键词，在市场里搜「查词」「字典」「英汉」也能找到。

Renamed to "Offline dictionary", with a one-line description.

- The plugin and its entry in the translation service list are now called "Offline dictionary" instead of "ECDICT Offline Dictionary"; ECDICT, the name of the word list, stays in the description and credits.
- The description now says in one line what it does, and the main category is Utilities.
- Lookups and the word list are unchanged.
- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.
- The market page gets screenshots: a word lookup in Quick translate, an inflected form, and a Chinese-to-English lookup.
- Search keywords added, so "translation" or "word lookup" find it in the market.

## 1.0.0

首个版本。

First release.
