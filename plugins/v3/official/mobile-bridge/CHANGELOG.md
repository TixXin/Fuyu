# 更新记录 · Changelog

## 0.3.0

- 同一 Wi‑Fi 下的手机能自己找到这台电脑：电脑用 mDNS 回答手机的查找，手机点「连接」后岛上弹出确认，两边显示同一个 6 位核对码再点允许，不用扫码。设置里可以关掉「让同一 Wi‑Fi 下的手机找到这台电脑」。
- 手机连上时，电脑在加密的欢迎消息里一并告诉它中继地址，不扫码配上的手机离开家里 Wi‑Fi 也能走中继；改了中继设置，手机下次连上就跟着更新。

- Phones on the same Wi-Fi can find this computer on their own: the computer answers lookups over mDNS, and tapping Connect on the phone asks you on the island with a 6-digit check code both sides show; no QR code needed. Turn off "Let phones on the same Wi-Fi find this computer" in the settings to stop it.
- When a phone connects, the computer also sends its relay address in the encrypted welcome, so a phone paired without the QR code can use the relay away from home, and relay changes reach the phone the next time it connects.

## 0.2.0

- 手机 App 的水母能「跟随电脑」：把岛上选的水母画风发给手机，换了画风手机跟着换（要浮屿 0.3.17-beta.5 起，且「主题市场」开着）。

- The phone app's jellyfish can match the computer: the jellyfish look picked on the island is sent to the phone and follows when it changes (needs Fuyu 0.3.17-beta.5 or later with the theme market on).

## 0.1.0

- 第一版：扫码配对手机（二维码 5 分钟内有效、只能用一次），已配对设备列表能看当前链路、一键吊销；局域网、Tailscale、自建中继三路连接，端到端加密；手机可以看和回复 AI 会话、处理审批、同步待办；可选「允许远程控制桌面」和「手机连着时不让电脑休眠」，默认都关。

- First version: pair a phone with a one-time QR code that lasts 5 minutes, see each paired device's current link and revoke it with one click; connect over LAN, Tailscale or your own relay, end-to-end encrypted; the phone can read and answer AI sessions, handle approvals and sync todos. "Allow remote control of the desktop" and "Keep the computer awake while a phone is connected" are optional and off by default.
