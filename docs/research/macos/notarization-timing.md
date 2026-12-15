# Mac 发版公证：别人要多久、流程一样吗

> 日期：2026-12-14。问题：其它软件的 Mac 发版是不是同样的流程、同样的耗时。范围：苹果开发文档与开发者论坛；公开仓库的 GitHub Actions 日志（2026-12-01 到 12-13 的成功任务）。相关任务：G1.13

## 结论

- **流程基本一样**：Developer ID 签名、交给苹果公证、贴票据、发布。区别在公证几次：很多 Tauri 项目只公证应用一次（Tauri 的默认做法），我们公证应用和 dmg 两次。
- **耗时不一样**：抽到的 7 个项目共 21 次公证，每次 0.3 到 1.6 分钟。我们 4 次是 24 到 29 分钟。苹果文档写的是多数 5 分钟内完成，98% 在 15 分钟内。我们明显属于被额外审查的那 2%。
- **原因多半是账号新**（推断，苹果不公开标准）：我们 12-12 才第一次提交公证。苹果工程师在论坛上的说法是，个别上传会被扣下做深入分析，提交多了系统认得你的应用，延迟会变少。这不是保证。
- **建议**：先不改流程。看接下来两三次发版公证是否降到几分钟；150 分钟的任务上限留着兜底。如果一直是二十几分钟，再改成只公证 dmg 一次。

## 详细

### 实测对比

「单次公证」是日志里提交到结果返回的时间；「Mac 任务」是一个 GitHub 任务从开始到结束的时间，含编译。

| 项目 | 单次公证（分钟） | 抽样次数 | Mac 任务（分钟） | 日志 |
|---|---|---|---|---|
| Handy | 0.5 | 4 | 9–13 | [任务](https://github.com/cjpais/Handy/actions/runs/48410293140/job/148683702389) |
| Cap | 0.8 | 2 | 33 | [任务](https://github.com/CapSoftware/Cap/actions/runs/49123480869/job/151110022304) |
| Jan Agent CLI | 0.3–0.4 | 3 | 22–29 | [任务](https://github.com/janhq/jan/actions/runs/48035346297/job/147370627980) |
| Ghostty | 0.7 | 1 | 5 | [任务](https://github.com/ghostty-org/ghostty/actions/runs/49050143598/job/150877152735) |
| Ollama（一次发版交 3 次） | 0.4–1.6 | 6 | 32 | [任务](https://github.com/ollama/ollama/actions/runs/48716800581/job/149753271661) |
| Clash Verge Rev | 0.6 | 1 | 26 | [任务](https://github.com/clash-verge-rev/clash-verge-rev/actions/runs/49169697979/job/151257560379) |
| NextAI Translator | 0.4–0.6 | 4 | 8–19 | [任务](https://github.com/nextai-translator/nextai-translator/actions/runs/48977337795/job/150642096767) |
| **浮屿** | **24.4–29.4** | 4 | **66** | [任务](https://github.com/TixXin/Fuyu/actions/runs/49236610061) |

浮屿的 4 次：三次打包的应用公证 26.6、29.4、24.5 分钟，dmg 公证 24.4 分钟。安装包大小不是原因：我们的 dmg 是 27 MB，Ollama 是 226 MB。

样本是随手挑的知名开源项目，不代表全部；这些都是老账号，看不到它们第一次公证花了多久。

### 第一次公证卡很久是常见的

论坛里多个帖子报告新账号首次提交停在 `In Progress` 一天到几天。苹果工程师的回复（[814827](https://developer.apple.com/forums/thread/814827)、[813441](https://developer.apple.com/forums/thread/813441)）：没有官方时间，经验上一两天到几天会放行，超过一周再发帖。我们 12-12 07:12（UTC）的首次提交到 12-14 仍未出结果，和这个现象一致；它不影响后面的提交。

### 只公证一次的做法

苹果的[打包文档](https://developer.apple.com/documentation/xcode/packaging-mac-software-for-distribution)写明：嵌套容器只公证最外层。公证 dmg 时会同时给里面的应用发票据（[公证流程文档](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)）。

对我们的做法会是：构建时不公证，只公证 dmg，然后给 dmg 和应用分别贴票据，再用贴过票据的应用重打自动更新用的 `tar.gz`。**没有实测过**。代价：dmg 里的那份应用本身没贴票据，用户拖进应用程序后首次打开可能要联网核对。按现在的速度能省约 25 分钟；如果以后降到一两分钟，就不值得改。

## 来源

- [Customizing the notarization workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)（苹果文档，耗时说法与嵌套票据）
- [Packaging Mac software for distribution](https://developer.apple.com/documentation/xcode/packaging-mac-software-for-distribution)（苹果文档，只公证最外层）
- [论坛 814827](https://developer.apple.com/forums/thread/814827)、[论坛 813441](https://developer.apple.com/forums/thread/813441)（苹果工程师回复与用户报告）
- 上表各条日志链接（2026-12-14 读取；GitHub 日志 90 天后过期）
