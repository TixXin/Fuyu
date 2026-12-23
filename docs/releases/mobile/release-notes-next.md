# 手机 App 0.2.0 更新说明（草稿）

> 版本号 `0.2.0`，发版前核对见 [preflight-next.md](preflight-next.md)。内容按 `mobile-v0.1.0`（0.1.0，iOS 构建 2 / 安卓首个安装包）到现在 `src/mobile`、`packages/mobile-client` 的改动整理，只写用户能感觉到的。
> 不在这版里宣传的：手机上新建会话（代码里 `NEW_SESSION_ENABLED = false`，入口不显示）、iOS 的局域网叫醒按钮（`IOS_WAKE_ON_LAN_MULTICAST_ENTITLED = false`）。
> 配对需要电脑端「手机远控」插件 0.39.0 以上，市场里现在是 0.39.4（2026-12-23 核对，要求电脑版 0.3.18-beta.4 以上，和 0.4.1 不绑定）。

## App Store「此版本的新增内容」

### 简体中文

```text
重要：局域网配对换了新的核对方式
• 点「连接」后，手机和电脑显示同一个 6 位核对码，两边都确认一致才会配对。找到多台电脑时按指纹挑自己的那台。
• 旧版手机 App 从这次起只能扫码配对，请更新到新版。已经配好的电脑不用重新配对。
• 电脑上的「手机远控」插件请更新到最新版；插件太旧时仍可扫码配对。
• 局域网发现现在默认关闭，要在电脑「手机远控」里打开「让同一 Wi‑Fi 下的手机找到这台电脑」。

新增
• 锁屏和灵动岛实时进度：看到哪台电脑上的代理在做什么、做了多久、是否在等你。默认不显示会话标题，可以在「锁屏提醒」页点「预览 20 秒」先看看。没配带推送的中继时，锁屏或切到别的 App 后，卡片会停在你离开浮屿那一刻的状态，重新打开才更新；不想看可以在「锁屏提醒」页关掉。
• 发图前自动缩小到长边 2048，发送更快，超限时的提示更清楚。
• 打开「操作电脑前用面容 ID / 指纹确认」后，发消息、改权限档和遥控桌面也会先确认本人；切到多任务界面时不再露出会话内容。
• 「锁屏提醒」页新增「通知不显示正文」，打开后锁屏和横幅只写通用文案。更新后请先打开一次 App，推送才能重新显示内容。

改进与修复
• 配对码里的电脑和已配对的身份不一样时，先问你要不要替换，不再静默替换。
• 电脑拒绝从手机续聊或发送时，写明原因。
• 中继断线、重连、取消配对更稳定。
• 打开旁白时，「添加附件」菜单里的选项都能读到。
• 不加密的 ws:// 地址只在局域网和 Tailscale 里使用；公网上的自建中继要用 wss://。
```

### English

```text
Important: pairing over local Wi‑Fi now uses a new check code
• After you tap Connect, the phone and the computer show the same 6-digit code, and pairing happens only when both sides confirm it. If several computers are found, pick yours by its fingerprint.
• Older versions of the app can now pair only by scanning the code, so please update. Computers you already paired stay paired.
• Update the Phone remote plugin on your computer too. With an older plugin, scanning the code still works.
• Local network discovery is now off by default. Turn on "Let phones on the same Wi‑Fi find this computer" in Phone remote on your computer.

New
• Live progress on the Lock Screen and Dynamic Island: which computer, which agent, what it is doing, for how long, and whether it is waiting for you. Session titles are hidden by default, and you can preview it for 20 seconds under Lock screen alerts. Without a relay that has push set up, the card stays as it was when you left the app or locked your phone, and updates when you open the app again; you can turn it off under Lock screen alerts.
• Photos are resized to 2048 px on the longest side before sending, with clearer messages when a file is too large.
• With "Confirm with Face ID / fingerprint before acting" on, sending messages, changing the permission mode and controlling the desktop also ask first, and the app switcher no longer shows session content.
• New "Hide notification content" switch under Lock screen alerts: the Lock Screen and banners show only a generic line. After updating, open the app once so notifications can show their content again.

Improvements and fixes
• If a pairing code belongs to a computer whose identity changed, the app asks before replacing it.
• When your computer refuses a follow-up from the phone, the app says why.
• More reliable relay reconnects and unpairing.
• With VoiceOver on, every choice in the Add attachment menu can now be reached.
• Unencrypted ws:// addresses are now used only on your local network or Tailscale. A self-hosted relay on the public internet needs wss://.
```

## Google Play / 安卓安装包说明（500 字以内）

### 简体中文

```text
• 局域网配对换了新的核对方式：两边确认同一个 6 位核对码才配上。旧版 App 只能扫码配对，请更新。已配好的电脑不用重配。
• 电脑端「手机远控」插件请更新到最新版，局域网发现要在电脑上打开。
• 新增锁屏进度通知（安卓 16 起为实时更新），默认不显示会话标题。
• 电脑页新增「尝试叫醒电脑」（同一局域网，电脑插网线并开启网络唤醒）。
• 通知按类型分开，可在系统设置里单独调。
• 发图前自动缩小；从「文件」里选的附件显示原文件名；修复大字号下底部标签被裁切。
• 本人确认扩大到发消息、改权限档和遥控桌面。
• 配对码、审批、剪贴板和电脑画面默认禁止截屏，可在设置里关掉。
```

### English

```text
• New check code for Wi‑Fi pairing: both sides confirm the same 6-digit code. Older app versions can only pair by scanning, so please update. Paired computers stay paired.
• Update the Phone remote plugin and turn on discovery on your computer.
• New progress notification (Live Updates on Android 16).
• Wake your computer (Wake-on-LAN).
• Identity check covers sending and desktop control.
• Smaller uploads; real file names; tab clipping fixed.
• Screenshots of codes and approvals are blocked.
```

## GitHub Release 正文补充（安卓安装包）

沿用 `mobile-v0.1.0` 的写法，加上面安卓的中英文两段，并写明：

- 覆盖安装即可，用同一个正式签名，配对和设置保留。
- 写一句「检查更新」修好了：0.1.0 里这个按钮查不到任何新版，请从本页或官网下载这一版，以后按钮就能用（E113.19.77）。
- 发布时加 `--latest=false`，否则桌面版的备用更新源会断（见 [launch-status.md](launch-status.md)）。
- `SHA-256` 和支持架构按实际安装包填。

## 审核备注要补的一段

[store-listing.md](store-listing.md) 第五节的审核备注按 0.1.0 写的，送审新版时在末尾加：

```text
8. Live Activity (new in this version): in demo mode open Settings › Lock screen alerts and tap "Preview 20s". The Lock Screen / Dynamic Island shows four sample states (start, update, waiting for approval, done) with no computer and no server. Lock the device during the preview to see it.
9. Local network pairing (changed in this version): pairing with a real computer now shows a 6-digit check code on both sides. It is not needed for review; demo mode covers all screens.
```

## 发版前还要看一眼

- 网页版密钥存储（`E113.19.71`）和推送密钥、通知隐藏正文、安卓防截屏（`E113.19.72`）两批都已补进来。
- 上面的按钮名要和最终包里的界面对一遍。
