---
status: accepted
last_reviewed: 2026-12-25
---

# 系统权限 `os-permission/v1`

> 状态：2026-12-25 定了，是[系统能力](system-capabilities.md)第 3 个的细则。Mac 真机上还没对过。

**只管一件事**：Mac 系统自己要用户点头的那几样，现在给了没有，缺的去哪里给。

**不是什么**：不是给插件设权限。每个插件问到的答案都一样；不记是谁问的，不拦任何插件，也不多弹一个浮屿自己的框。

## 契约

契约在 `src/fuyu/sdk/system/desktop/`，实现在 `src/fuyu/app/system/desktop/src/permission/`。放桌面组而不是地基组，因为要用到辅助功能和窗口那一组的代码。

| 方法 | 做什么 |
|---|---|
| `state(name, target?)` | 只看，**永远不弹框**。回 `granted`（给了）、`missing`（没给，或者还没问过）、`unknown`（系统不让看）、`not-needed`（这个系统用不着） |
| `open_settings(name)` | 打开系统设置里对应的那一页。同一样 10 秒内只开一次。没有这一页的回 `unsupported` |
| 事件 `changed` | 某一样的状态变了。只在有人听（插件，或者开着的设置页）、又有缺的时候才查：打开设置页后 3 分钟内每 2 秒查一次，平时每 30 秒一次 |

没有「替我去问」这个方法。系统自己的框，只在用户真的用到时由主程序弹一次：第一次按截图键弹系统的框，再按就打开设置页。

`missing` 不分「没问过」和「拒绝了」：辅助功能和屏幕录制，系统本来就分不出来。

名字就是报错里用的那几个，插件拿到 `os-permission` 错误就能直接拿去问：

| 名字 | 怎么看 | 缺了什么不能用 |
|---|---|---|
| `accessibility` | `AXIsProcessTrusted` | 自动粘贴、取选中的文字、挑中具体的终端窗口、聊天软件的未读数 |
| `screen-recording` | `CGPreflightScreenCaptureAccess`。允许以后要重开浮屿 | 截图、框选翻译、取色 |
| `automation` | `AEDeterminePermissionToAutomateTarget`，不许它弹框；要说是对哪个程序（`target` 是包标识或路径），没说、或者对方没开着就是 `unknown` | 控制「音乐」、Spotify，切终端标签 |
| `pasteboard` | `NSPasteboard.accessBehavior`（15.4 起，只在主线程）；只有「总是允许」算给了；更早的系统是 `not-needed`；一时看不了就照上一次看到的回 | 剪贴板历史 |
| `notifications` | 现在回 `unknown`：通知中心的授权状态在外壳里，还没有给出读法 | 岛关着、全屏时的提醒 |
| `keychain`、`files-and-folders` | 系统不给问，一问就会弹，所以一律 `unknown` | 读旧密码；读桌面、下载、文稿 |
| `microphone` | `AVCaptureDevice.authorizationStatusForMediaType(AVMediaTypeAudio)`（不弹框；程序包没有 `NSMicrophoneUsageDescription` 时算 `missing`）；未问过、受限、拒绝都算 `missing` | 语音输入、用麦克风录音的插件 |

定位、摄像头、蓝牙：新版还没有功能用到，等用到时在同一个提交里加，现在不先占位置。

钥匙串逐条允许不在这个契约里：它要列条目、要真的弹框，是正式版之前的另一件活，归 `secrets`。

Windows：`state` 全部 `not-needed`，`open_settings` 回 `unsupported`。

## 设置里的「系统权限」一页（只在 Mac 上有）

一样一行：名字、缺了什么不能用、现在的状态。没给的带「去系统设置」按钮。`unknown` 的写「用到时系统会问」；还没问到结果时写「正在检查…」，两样不混。最下面有「重新检查」按钮，按了重新问一遍。这一页开着时自己听 `changed`，在系统设置里改了，不用点回来状态也会变；换到别的页或关掉窗口就不听了。不用重开浮屿（屏幕录制例外，系统要求重开，就照实写）。

从没问过系统的程序，不在系统设置的列表里。没给的那一行写明怎么办：辅助功能和屏幕录制点「+」加上；剪贴板要先用一次剪贴板历史，等系统问过才会列出来。

自动化是按程序给的，这一页不指定程序，所以写「用到时系统会问」。

系统里一样都用不着时（Windows），没有这一页，搜索里也搜不到。

## 插件怎么用

插件遇到 `os-permission` 错误：说一句人话（什么没做成、要允许哪一样），给一个按钮，按下去叫 `open_settings`。消息、截图、翻译、划词、动作现在各写各的句子和网址，要换成这个。

插件拿到 `missing`，**只在用户做了那个动作时才说**，不许一打开页面就提醒。

插件测试用 `FakeOsPermission`：没设过的当 Windows 回。
