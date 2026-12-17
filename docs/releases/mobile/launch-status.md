# 手机 App 上线还差什么

2026-12-17 核对，随进度更新这一份。目标：iOS 先到 TestFlight，再提交 App Store 审核；安卓走到能发正式包。逐步点法仍看 [owner-steps.md](owner-steps.md)，这里只列现在的状态和还差的事。

## 现在的状态

| 项 | 核对结果（2026-12-17） |
|---|---|
| 版本 | `0.1.0`，iOS 构建号 1。**商店包已出**：`src/mobile/ios/build/app-store/export-0.1.0-1/Fuyu.ipa`（约 27 MB，Apple Distribution 签名，产物检查全过），还没上传 |
| 苹果账号与签名 | 开发者账号已生效，Xcode 已登录。钥匙串里只有开发证书；上架用的发布证书由 Xcode 在账号里托管，12-17 出商店包时自动签上了，通知扩展的 App ID 也自动登记了 |
| 出包脚本 | `node scripts/mobile/ios-release.mjs --app-store` 12-17 第一次真跑，修了 5 处后跑通（`57a3a485e`、`dca964f2e`）。安卓正式包脚本同一天第一次真跑，见下面「安卓」 |
| App Store Connect | 没登录：ego 浏览器打开 `appstoreconnect.apple.com/apps` 跳到登录页（页面留着没关）。App 记录、隐私问卷、截图都没有开始的记录 |
| 隐私政策页 | `https://fuyu.ing/privacy` 和中文页都返回 200 |
| 商店文案、审核备注 | 中英文都写好了（[store-listing.md](store-listing.md)），字数在上限内。审核备注 12-17 在模拟器里按现在的 App 重走并改写（原来有 6 处对不上，第 5、6 步的入口已不存在） |
| 商店截图 | 没有。只有 `iPhone 17` 一台模拟器，商店要 6.9 英寸的尺寸 |
| 安全复审 | [security-review.md](../../investigations/mobile/security-review.md) 的 S-01 到 S-14 都标了已修并带测试；回归复审和体验复审别的会话正在写 |
| 走查问题单 | [launch-audit.md](../../investigations/mobile/launch-audit.md) 里 P0、P1 清零，P2 剩 L-78 |
| 推送 | 代码齐了，真推送一次没测：苹果推送密钥没建（`~/fuyu-keys/` 不存在） |
| 官方托管中继 | 代码齐了，`OFFICIAL_RELAY_URL` 是空的，App 里不显示这个选项。12-10 部署的测试中继是旧代码，有已修的高危问题 S-14，开放前要重新部署 |
| 真机 | 用户的 iPhone 18 Pro 已连上这台 Mac，装过开发签名的 Release 包；真机验收（任务 E113.19.13）没开始 |
| 安卓 | 正式签名库没建。出包脚本 12-17 用一次性试验签名库在 winrel 真跑了一遍，修了三处（签名没生效等）后签名、64 位、目标版本都过，只剩一条内网地址扫描，修复已提交，要等推到 `origin/main` 后再跑一次确认。**正式包只能在 winrel 的终端里出**（签名库和口令不经 Mac 传），见 [build-and-release-checklist.md](build-and-release-checklist.md) |

## 一、我直接做的

| # | 事 | 状态 |
|---|---|---|
| 1 | 接手任务 E113.19.7–.13，写这份清单 | 已做 |
| 2 | 改出包脚本：没有本机发布证书时交给 Xcode 自动签名，不在第一步就停 | 已做 `57a3a485e` |
| 3 | 实际跑一次商店归档和导出，过全部产物检查，拿到 `.ipa` | 已做 `dca964f2e` |
| 4 | 模拟器验收：演示模式按审核备注逐步走一遍 | 已做（中文全程、英文主要页面）：7 步都能走通，没有崩溃；发现的问题记在 [phase2-issues.md](../../investigations/mobile/phase2-issues.md) Q-131、Q-132，Q-131 已修 `df398d653` |
| 5 | 拍商店截图：6.9 英寸，中英文各一套 | 待做 |
| 6 | 对着新包核对商店文案和审核备注里的按钮名 | 已做 `0c961e850`；英文待办页和桌面视图只对过源码 |
| 7 | 真机验收里不用推送的部分：配对假电脑、会话、审批、待办、剪贴板、文件、电脑页、桌面视图、冷启动时间、切后台 | 待做（要手机解锁） |
| 8 | 安卓：正式包脚本真跑 | 已做到签名和产物检查；修复推上去后再跑一次、把试验包装进安卓模拟器走一遍主流程 |
| 9 | 上传构建到 TestFlight、建 App 记录、填商店文案和截图 | 等下面「二」的第 1 条 |
| 10 | 提交审核 | 提交前在对话里写明版本、构建号和文案，等一句话 |

## 二、要你本人做的

一次看完，按顺序做。前 3 条做完就能到 TestFlight。

| # | 去哪 | 做什么 | 大约 | 卡住什么 |
|---|---|---|---|---|
| 1 | Chrome 打开 `appstoreconnect.apple.com` 和 `developer.apple.com/account` | 登录（密码和验证码只能你输）；顶部有待同意的协议就看过再同意。登录好告诉我，建 App 记录、填文案、传截图我来 | 3 分钟 | TestFlight、送审 |
| 2 | 回一句话 | 出口合规选哪一种：A「符合豁免」（开源、只用公开标准算法，常见选法），B「不豁免」（要另交材料）。事实和依据见 [privacy-and-compliance.md](privacy-and-compliance.md) 第四节，这是法律声明，要你判断 | 5 分钟 | 每个构建能不能发给测试员 |
| 3 | 回一句话 | 隐私问卷按「收集设备标识、不关联身份、不用于追踪、只用于应用功能」填，你确认这个说法；我填好后发布那一下等你点头 | 2 分钟 | 送审 |
| 4 | `developer.apple.com/account/resources/authkeys/list` | 建一把勾了 APNs 的推送密钥，下载后放到 `~/fuyu-keys/apns.p8`，只把 Key ID 告诉我（[owner-steps.md](owner-steps.md) 第 2 步有命令）。文件内容不要发出来 | 5 分钟 | 锁屏提醒的真机测试 |
| 5 | 回一句话 | 官方托管中继首版开不开。不开：App 只能同一 Wi‑Fi 直连或用户自建中继，锁屏提醒也要用户自建网关，首版能上架但出门就用不了。开：要一台服务器和一个子域名，买不买、放哪、域名解析都要你定和操作，定了以后部署我来 | 定方向 1 分钟 | 出门可用、锁屏提醒 |
| 6 | iPhone | 手机解锁放在 Mac 旁边，我装包和点界面验收；装 TestFlight App，接受测试邀请 | 配合 10 分钟 | 真机验收 |
| 7 | winrel 的终端 | 建安卓正式签名库（放 winrel 上、仓库外），口令自己记进密码管理器，再在那个终端里跑 `node scripts/mobile/android-release.mjs --local` 按提示输口令（[owner-steps.md](owner-steps.md) 第 8 步）。只在要发安卓正式包时做 | 10 分钟加编译 20 分钟 | 安卓正式包 |
| 8 | 回一句话 | 提交审核前我会写明版本号、构建号和文案摘要，等你说「提交」 | 1 分钟 | 送审 |

## 三、可以放到首版之后的

- Google Play 上架（注册费 25 美元，个人账号要 12 人测满 14 天）和 Firebase 安卓推送。
- 中国大陆区上架（要 App 备案）。
- iPad 专门适配。
- 走查 P2 的 L-78（最小屏加最大字号下个别地方折行）。
- `fuyu.ing` 国内打开慢、`www.fuyu.ing` 404、官网副本缓存键（改 Cloudflare 要你点头）。
- 命令行自动上传 TestFlight（要另建一把 App Store Connect 密钥）。
