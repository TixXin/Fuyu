# 手机 App「还没连电脑」首页怎么设计

> 日期：2026-12-10。问题：用户觉得手机远控 App 的空首页（半调点阵水母 + 扫码按钮）太丑、和浮屿 logo 不一致，要求全网调研后至少出 5 种方案。范围：Happy、Claude 手机版 Remote Control、ChatGPT 里的 Codex、微软 Phone Link、WhatsApp、Telegram、Discord、Apple Watch / AirPods 配对、Steam Link、KDE Connect、LocalSend、Duolingo、NN/g 的空状态文章、Nothing OS。相关任务：E113.6。

## 结论

- **同类产品基本都在用「步骤清单 + 扫码 + 粘贴兜底」**。例如 Happy 的「Link Your Computer」：三步编号，主按钮扫码，次链接「Can't scan QR code? Paste link instead」。浮屿手机版一定要保留「粘贴配对码」。
- **还没人把吉祥物做成配对主角**（Duolingo 这类是在别的场景）。浮屿有现成的水母和状态表情，这是能做出差异的地方。用水母，就必须用桌面端那只：同一造型、同一套状态色、同样的 7 种画风。不再画一只新的。
- **空首页要分清三种状态**：从没配过、配过但电脑离线、正在连。参考 NN/g 的空状态三原则，以及 Happy 的离线页（「This screen updates as soon as it connects」）。
- **局域网自动发现**（Steam Link、KDE Connect、LocalSend）不用输入任何东西，但失败多：AP 隔离、访客网络、iOS 本地网络权限。必须有扫码兜底，电脑端也要加 mDNS 广播。
- 据此在 [设计预览](../../design/mobile-app/preview.html) 出了 7 种方案（1A–1G），等用户挑。

| 方案 | 思路 | 参考 |
|---|---|---|
| 1A 画出配对码在哪 | 插画就是操作说明：电脑上的岛展开露出二维码 | WhatsApp 关联设备、Telegram 扫码登录 |
| 1B 水母带你走三步 | 吉祥物打招呼 + 三步清单 | Happy、Phone Link、Duolingo |
| 1C 自动找电脑 | 水母发波纹，列出同一 Wi‑Fi 的电脑，点连接后电脑上确认 | Steam Link、KDE Connect、LocalSend、AirPods 弹卡 |
| 1D 首页就是取景框 | 取景框直接放首页，水母趴在框上，相机权限按需申请 | Discord、Telegram 扫码登录 |
| 1E 先看能做什么 | 价值卡片轮播，按钮固定在底部 | Happy 的首屏卖点 |
| 1F 大字 + 睡着的水母 | 极简排版，配对成功时水母醒来变绿 | Apple Watch 把品牌动画当配对仪式 |
| 1G 四色水母 + 示例会话 | 先展示连上后的样子，教会用户四种状态色 | NN/g「就地教会用户」 |

## 详细

- **Happy**（开源的 Claude Code / Codex 手机客户端）
  - 首屏：大标题加三条卖点（端到端加密、不要邮箱、开源）。
  - 「Link Your Computer」：三步编号，扫码为主，粘贴链接兜底，另有「Prefer the terminal?」命令行装法。
  - 电脑离线：单独一页，已完成的步骤打勾，配排障入口。
  - 文案取自它仓库里的翻译文件。
- **Claude 手机版 Remote Control**
  - 电脑终端出链接和二维码，手机 Code 标签列出会话，在线的带绿点。
  - 手机上没配对时的空屏长什么样：未核实。
- **ChatGPT 里的 Codex**
  - 电脑上走 设置 › Connections › Control this Mac 出码；手机扫码后确认是同一账号。
  - 手机上的空屏：未核实。
- **Phone Link**
  - 电脑端先要勾「I have the Link to Windows app ready」，才出现二维码；兜底是手动输码。
  - 可借鉴：先确认用户准备好了。
- **WhatsApp、Telegram、Discord**
  - 都是 设置 › 设备 › 扫码，码很快过期，Discord 是 2 分钟。
  - Discord 扫完还要在手机上确认一次。
- **Apple Watch**：手表显示一团粒子动画，iPhone 读这团动画完成配对；兜底是手动配对。**AirPods**：靠近手机就弹出半屏卡片。
- **Steam Link、KDE Connect、LocalSend**
  - 都靠局域网自动发现。
  - 常见失败原因：AP 隔离、访客网络、2.4G 和 5G 分开。
  - LocalSend 给设备起俏皮的随机名。
- **Duolingo**：吉祥物居中，配对话气泡，并提前告诉用户还有几步。
- **NN/g 空状态**：说清现在是什么状态、就地教会用户、给一条直达的操作。
- 没查到或没核实：Omnara 的界面、Linear 的扫码登录、Headspace 的呼吸动画（只有第三方文章提到）。

## 来源

- https://github.com/slopus/happy/blob/main/packages/happy-i18n/translations/en.json
- https://code.claude.com/docs/en/remote-control
- https://learn.chatgpt.com/docs/remote-connections
- https://openai.com/index/work-with-codex-from-anywhere/
- https://support.microsoft.com/en-us/topic/phone-link-requirements-and-setup-cd2a1ee7-75a7-66a6-9d4e-bf22e735f9e3
- https://faq.whatsapp.com/1317564962315842/?cms_platform=web
- https://docs.smarsh.com/docs/telegram-desktop-and-web-instructions
- https://support.discord.com/hc/en-us/articles/360057027354-How-to-Login-to-your-Account
- https://appleinsider.com/articles/15/05/05/apple-watch-particle-cloud-pairing-method-likely-revealed-in-new-patent
- https://support.apple.com/109015
- https://tech-insider.org/au/steam-link-setup-2026/
- https://userbase.kde.org/KDEConnect
- https://itsfoss.com/localsend/
- https://screensdesign.com/articles/duolingo-onboarding-design/
- https://www.nngroup.com/articles/empty-state-interface-design/
- https://androidauthority.com/nothing-os-3-hands-on-3488739
