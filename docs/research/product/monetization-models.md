# 浮屿收费模式：订阅、买断与增值服务

> 日期：2026-12-17（文中价格、费率、star 数都是这天查的，会变）。问题：用户问「AI 时代人人都能写软件，浮屿又是开源项目，它还能收哪些钱——订阅、买断、增值服务——各怎么定价、怎么收款、有什么法律和口碑风险，建议怎么走」。范围：四路联网调研——① 竞品和相似产品的定价（Mac / Windows 刘海岛、AI 代理伴侣与手机远控、启动器、国内单功能工具，V2EX / 少数派上的用户态度）；② 开源（GPL / AGPL）桌面软件的收费案例、公开收入数字、「vibe coding」后的护城河评论；③ 可收费的增值服务（中继与推送、云同步、AI 额度、插件市场、团队版、支持者权益）和成本；④ 大陆个人能用的收款渠道、税务、应用商店、AGPL 约束。来源是官网定价页、官方文档、GNU GPL FAQ、V2EX、Lemmy、Hacker News、行业博客；Reddit 没抓到。不是法律或税务意见。相关任务：D114
>
> 已有结论不重复：商业模式大方向见 [competitive-landscape.md](competitive-landscape.md) 结论 8；Mac 刘海应用价格见 [macos-notch-apps.md](../macos/macos-notch-apps.md)；手机 App 账号、苹果内购、ICP 证见 [mobile-app-accounts-and-costs.md](../platform/mobile-app-accounts-and-costs.md)；官方中继「先免费」见 [hosted-relay-checklist.md](../../releases/mobile/hosted-relay-checklist.md)；支持页与签名经费见 [D114](../../tasks/0-archive/D/D114.md)；插件作者赞助见 [plugin-developer-gap-analysis.md](../plugin/plugin-developer-gap-analysis.md)。

## 结论

### 1. AI 时代的前提：代码不值钱了，收「代码里的功能」站不住

- **浮屿的代码谁都能合法拿走、改、再发、甚至卖。** 浮屿是 AGPL-3.0，派生自 GPL-3.0 的 fly-island。GPL 允许任何人卖副本 [81]；AGPL 第 10 条不准对用户再加限制 [85]，所以就算浮屿在代码里加激活校验，别人删掉校验再发也是合法的。
- **AI 让「删锁重发」和「照着重写」都变得很便宜。** 2026 年已经有人用 AI 把 Photopea 的离线版重组成约 330 个文件、换成 GPL 重发并自称原创 [46]；也有人用 Claude 写了「Rust 版 Adobe 套件」走红，但基本功能大量不可用 [47]。
- **人们仍然愿意付钱的，是 AI 一天做不出来的东西**：
  - 信任：签名、公证、自动更新、长期维护记录。远程控制电脑和审批 AI 代理都涉及安全，用户不会随便装来路不明的分叉 [45]。
  - 有真实运行成本的服务：中继、推送、同步、托管 AI。Home Assistant 软件免费，云订阅 6.5 美元/月 [35]；Obsidian 软件免费，Sync 4 美元/月 [38]。
  - 省事：Ardour 源码免费，官方安装包要付钱，Windows 上几乎没人自己编 [24][25]；Krita 官网免费，商店付费版下载量只有官网的约 0.4%，却够养一名全职维护者 [28]。
  - 品牌、社群和迭代速度。评论的共识是：写代码只是入场券，护城河在分发、信任和边角打磨 [44][45]。
- **所以浮屿收费的原则是：代码永远 AGPL、本地功能一个不锁，收的是「官方身份、托管服务、省事和支持」。** 这和 [competitive-landscape.md](competitive-landscape.md) 结论 8 的「开源免费 + 自愿支持 + 增值服务，不锁功能」一致，本文只是把它落到价格和渠道上。
- **不要指望赚大钱。** OBS 这种千万级用户的项目，Open Collective 年预算也只有约 9.6 万美元 [40]；Blender 2024 年收入约 310 万欧元，仍然亏损 [41]。支持者转化率只有零星个案，从 0.3% 到 12% 不等 [59][60]。600 星级别的项目，现实目标是「覆盖签名、服务器、模型成本，再有点结余」。

### 2. 浮屿能收什么、不该收什么

按「和浮屿的匹配度」从高到低：

| 排名 | 收费项 | 用户付的是什么 | 匹配度 | 先例 |
|---|---|---|---|---|
| 1 | **支持者身份**（一次性或按月，不锁功能） | 情感认同、名字进名单、徽章、抢先版 | 高，现在就能做 | Immich 25 美元个人 / 约 100 美元服务器，「不付钱也无任何限制」[30][31]；Obsidian Catalyst 25 美元起 [38] |
| 2 | **官方签名构建与商店上架** | 省事、可信、自动更新 | 高，但先免费上架 | Krita 商店付费 [28][29]；Ardour 付费下载 [24] |
| 3 | **托管中继 + 推送的高额度档** | 不用自建、稳定、离线推送 | 中高，成本真实但很小 | ntfy 5–20 美元/月 [48]；Pushover 一次性 4.99 美元 [49] |
| 4 | **端到端加密的云同步**（设置、待办、剪贴板） | 零配置、手机可用、历史版本 | 中，WebDAV 已免费，转化会低 | Obsidian Sync 4–5 美元/月 [38]；Joplin Basic 2.99 欧/月 [36] |
| 5 | **AI 额度包**（翻译、OCR、问 AI，BYOK 永远免费） | 不用申请 Key、国内直连、开箱即用 | 中，毛利真实，要封顶 | Zed 10 美元含 5 美元 token [42]；Raycast Pro 含 500 积分 [5] |
| 6 | **插件作者赞助**（清单 `funding` 字段） | 给作者钱，平台不抽成 | 中，近期只做按钮 | JetBrains 抽 15% [56]；uTools 抽成说法 15% 或 30%（未核实，两处来源冲突）[57] |
| 7 | **商业支持 / 团队服务**（部署协助、发票、私有插件源） | 企业要人负责 | 低，远期 | RustDesk 自建 Pro 11.88 美元/月起 [33]；Raycast Teams 15 美元/人/月 [5] |

**不该收的**（每条都有翻车先例）：

- **锁本地功能。** 浮屿已经把审批、多会话、提问作答免费给了。Vibe Island 的「看免费、动手收费」[4] 对浮屿来说等于「免费转收费」，会招骂，而且分叉可以合法删锁。
- **限插件数量或设备数。** uTools 7.0 起免费用户最多 10 个插件，社区说「有点败好感」「约等于强制收费」[8]。浮屿已经承诺永远不限插件数。
- **买断后改订阅、事后加限制、合同期内改条款。** V2EX 上「先买断后改订阅、老用户一刀切」最招恨 [23]；Raycast 2026-09 把 AI 改成积分计费，年付用户说合同期内被改条款 [6]。
- **BYOK 也要付费。** Raycast 自带 Key 也得先买 Pro，被骂 [6]。浮屿的 7 家模型 + 本机 Ollama 必须永远免费可用。
- **强联网校验。** 授权服务器一挂，全体付费用户受害（NotchNook 9 月授权失效引发差评潮，见 [competitive-landscape.md](competitive-landscape.md) 结论 8）。Immich 的做法是几乎不执行校验 [32]。
- **「商业授权（免 AGPL 义务）」或闭源商业版。** 浮屿约 16 位作者、没有 CLA，上游还是别人的 GPL 代码；只有版权人才能另发许可 [84]，要所有人同意，做不到。

### 3. 建议价目表（建议，未定）

锚点：刘海岛类一次性 10–20 美元（NotchNook Mac 15 美元、Windows 9.9 美元，Alcove 12.99 美元，Vibe Island 19.99 美元含 1 年更新）[1][2][3][4]；国内年费 Quicker ¥96/年、uTools ¥99/年 [9][11]；海外订阅 Raycast Pro 10 美元/月、Obsidian Sync 4–5 美元/月 [5][38]；推送 Pushover 一次性 4.99 美元 [49]。Windows 用户付费意愿明显低于 Mac（同一家 NotchNook 差一半）[1][2]。

| 档位 | 内容 | 人民币 | 美元 | 一次性 / 订阅 | 为什么这么定 |
|---|---|---|---|---|---|
| **免费版（永远）** | 全部本地功能、插件不限数量、BYOK AI、自建中继和 WebDAV 同步、官方中继的免费额度 | 0 | 0 | — | 开源项目的底线；免费额度只增不减，写成公开承诺 |
| **支持者** | 关于页名单、岛上徽章、抢先版通道、专属主题或水母配色；**不解锁任何功能** | ¥68 | $9.99 | 一次性，终身 | 低于刘海岛买断价（Windows 侧 $9.9 起），国内用户偏好买断 [21][10]；名字叫「支持者」，不叫「授权 / License」（Immich 因叫 license 被吐槽 [32]） |
| **大支持者** | 同上，名单置顶、可留一句话或链接 | ¥198 | $29 | 一次性 | 对标 Immich 25 美元、Obsidian Catalyst 25 美元起 [30][38] |
| **按月支持** | 同支持者；**连续满 12 个月自动送终身支持者**（JetBrains 式兜底） | ¥10/月 | $2/月 | 订阅，可随时停 | V2EX 上 JetBrains 式「订阅满一年送永久」最受欢迎 [21] |
| **浮屿云**（等服务上线再开） | 官方中继高额度、离线推送高额度、端到端加密云同步、30 天历史版本 | ¥88/年 | $2.99/月或 $24/年 | 订阅（服务有持续成本） | 低于 uTools ¥99/年 和 Joplin 约 €29/年 [9][36]；浮屿的数据只有 MB 级，成本远低于笔记同步 |
| **AI 次数包**（等托管 AI 上线再开） | 翻译、OCR、问 AI 用官方模型，不用自己申请 Key | ¥12 / 3000 次 | $1.99 / 3000 次 | **一次性次数包，不过期** | 重度用户每月 3000 次翻译成本约 0.75–2.25 美元（见详细第四节）；不做按月积分，避开 Raycast 式风波 [6] |
| **浮屿云 + AI** | 浮屿云 + 每月 3000 次 AI | ¥168/年 | $3.99/月或 $36/年 | 订阅 | 对标 Raycast Pro 10 美元/月里的同步 + AI，取更低价 [5] |
| **商业支持**（远期） | 部署协助、私有插件源、发票、响应时限 | 按单议 | 按单议 | 合同 | AGPL 下卖不了「免开源授权」，只能卖人和服务 |

补充：
- **iOS 手机 App 里只能用苹果内购**，中国区佣金 25%，小型企业计划 12%（见 [mobile-app-accounts-and-costs.md](../platform/mobile-app-accounts-and-costs.md)）。手机里的价格可以和桌面一样，少收的部分认了。现在中继清单已定「App 里不出现购买或会员字样」，开收费前要先改这条决定。
- **Mac 版不单独收费**，和 Windows 同一个支持者身份通用。NotchNook 买 Mac 送 Windows 的捆绑也说明跨端一起卖更顺（见 [competitive-landscape.md](competitive-landscape.md) 结论 8）。
- **试用、退款**：支持者不锁功能，不需要试用；浮屿云给 14 天全额退款（NotchNook 7 天 [1]，Alcove 14 天，见 [macos-notch-apps.md](../macos/macos-notch-apps.md)）。

### 4. 收款渠道：大陆个人能用的就这几家

| 用途 | 建议渠道 | 费用 | 要注意 |
|---|---|---|---|
| 国内支持者 | **爱发电** | 合计约 6%（支付 1% + 平台 5%，二手来源）[73] | 支持微信、支付宝 [71]；有 API 和 Webhook，能自动读名单、自动发支持者码 [72]；它定位是「赞助」，按「卖软件」宣传是否合规要问平台（未核实） |
| 国内备选 | 面包多 | 自称平均 3% [74] | 是否允许卖激活码、提现门槛未核实 |
| 国内零费率 | 微信赞赏码 / 支付宝收款码 | 0 | 名单要手动记；长期批量收款属「经营特征」，有税务风险 [75][76] |
| 海外支持者和订阅 | **Creem**（代收税的 MoR） | 3.9% + 0.40 美元/笔；出金 7 美元或 1% 取高 [61] | 大陆个人可以入驻，出金到本人支付宝；每笔最多 5 万元、每年 30–60 万元；满 50 美元才能提；新款可能冻结 7–12 天 [61][62] |
| 海外第二选择 | Paddle | 5% + 0.50 美元/笔 [63] | 个人不需要业务验证 [64]，但大陆个人能否过审只有二手经验，未核实 |
| 海外小额打赏 | Ko-fi + PayPal | PayPal 4.4% + 固定费，提现到大陆每笔 35 美元 [69][70] | 要攒钱再提；不如 Creem |
| 免费分发 | **Microsoft Store**（免费上架） | 个人注册免费 [78]；非游戏用自有支付 0 分成，用微软支付抽 15% [79] | 大陆个人在 Partner Center 填税务资料有障碍报告 [80]，所以先当免费分发渠道，不在商店里收钱 |
| 手机 | 苹果内购 / Google Play 结算 | 25% / 12%（中国区）| 只能用这个，见 [mobile-app-accounts-and-costs.md](../platform/mobile-app-accounts-and-costs.md) |

**不用的**：GitHub Sponsors 不支持大陆收款（只有港澳）[67]；Polar.sh 走 Stripe Connect，支持列表不含大陆 [66]；Lemon Squeezy 已停新注册、2027-03-31 关停 [65]；Open Collective 托管方抽 0–10% 不等 [68]，Open Source Collective 的具体费率和打款到大陆的方式未核实，D114 里约 10% 的说法也未核实。

**税务和主体**：
- 没登记个体户时，个人收入大概率按「劳务报酬」计税，预扣后次年汇算 [77]；预扣率 20%–40% 未取到法条原文，未核实。登记个体户后可按「经营所得」5%–35%（未核实），并能开微信、支付宝商户号。
- 用个人收款码收经营款不申报，会被大数据查到：2026 年有加油站被追缴 224 万元 [76]。海外 Creem 的收入也要在汇算时申报（推断，未核实）。
- **收费的托管中继和同步，在国内可能算「经营性互联网信息服务」，要 ICP 证；ICP 证只有公司能办**，个人和个体户办不了。这是灰色地带，开收费前要向省通管局要书面答复（详见 [mobile-app-accounts-and-costs.md](../platform/mobile-app-accounts-and-costs.md) 结论 6）。支持者身份不涉及托管服务，不受这条影响。

### 5. 风险

| 风险 | 会怎样 | 怎么防 |
|---|---|---|
| **分叉删掉校验再发** | AGPL 第 10 条下完全合法 [85]，没法用许可阻止 | 不做功能锁就没东西可删；真正能管的是名字和图标：注册商标后，分叉可以发，但不能叫「浮屿 / Fuyu」、不能用水母图标。Mozilla 就是靠商标让 Debian 改名 Iceweasel [86]；AGPL 第 7 条也允许保留商标权 [85] |
| **同名同图标卖安装包** | 用户分不清官方和山寨，出事算浮屿的 | **尽早注册「浮屿」「Fuyu」文字和水母图标商标**，仓库加商标政策说明。改名调研时只做过网页搜索、没查过商标局（见 [project-rename.md](project-rename.md)）；个人能否在中国申请商标、要多少钱未核实。Immich 加入 FUTO 后由 FUTO 申请了商标 [88][89] |
| **上 Mac App Store 被下架** | 2011 年 VLC 因 GPL 与 App Store 条款冲突，被自己的一位贡献者投诉下架 [87] | 浮屿含上游 GPL 代码和约 16 位作者的代码，**桌面版不上 Mac App Store**，走官网签名 + 公证的 DMG（和 [macos-notch-apps.md](../macos/macos-notch-apps.md) 建议一致）。手机 App `src/mobile` 没单独写许可，按根目录 AGPL 算（推断）；上架前要确认它的版权人是否都同意 |
| **授权服务器挂了** | 付费用户被锁，差评潮 | 支持者身份只影响徽章和名单，离线也不影响任何功能；浮屿云挂了退回自建或局域网 |
| **免费转收费的反弹** | Aseprite 改专有后社区分出 LibreSprite [26][27]；Bitwarden 被骂后两周改回 GPL [34]；Joplin 涨价有专门的抱怨帖 [37] | 一开始就把规则写清：本地功能永远免费、免费额度只增不减、买过的不收回；收费公告先发再上线 |
| **托管服务的责任** | 收了钱就要保证可用、保护隐私 | 同步必须端到端加密（Obsidian、Happy 都把这当卖点 [38][50]）；托管 AI 不用会拿数据训练的免费档（Gemini 免费档数据会被用于改进产品 [54]） |
| **双许可的门关死了** | 以后想出闭源版或卖商业授权都不可能 | 如果想留这条路，现在就要给新贡献加 CLA 或授权条款；代价是劝退贡献者。是否要做由用户定 |
| **收入太少** | 做了一堆收款，钱不够付签名和服务器 | 先只做成本最低的支持页；有成本的服务等用量起来再收 |

### 6. 建议路线

**现在（0–3 个月）：只收「支持」，不收服务**
1. 做 [D114](../../tasks/0-archive/D/D114.md) 的「支持」页：目标、收支、钱用在哪（苹果 99 美元/年，Windows 签名走免费的 SignPath）、支持者名单。
2. 国内开爱发电，用 Webhook 自动发支持者码；海外开 Creem。支持者码只控制徽章和名单，离线验签，不联网校验。
3. 在 README 和关于页写一段公开承诺：代码永远 AGPL、本地功能不锁、插件不限、BYOK 免费、免费额度只增不减。
4. 申请「浮屿」「Fuyu」和图标商标，仓库加商标政策。
5. 签名安装包上架 Microsoft Store（免费）；Mac 走签名公证 DMG。
6. 插件清单的 `funding` 字段在插件页显示赞助按钮，平台不抽成。
7. 官方中继按已定方案先免费、靠限额防滥用。

**有成本的服务上线后（官方中继用户上千、做了云同步或托管 AI）：开浮屿云**
1. 注册个体户，解决税和国内商户号。
2. 先在海外用 Creem 卖浮屿云，iOS 用内购；国内收费等通管局答复。
3. 中继的免费额度保持现状，浮屿云只卖「更高额度 + 同步 + 历史版本」。按 [OFFICIAL.md](../../../packages/mobile-relay/OFFICIAL.md) 的估算，一台 1 核 1 GB 小机器约能带 5000–10000 个已配对用户，所以免费层撑得住，收费是锦上添花。
4. 托管 AI 卖一次性次数包，不卖按月积分。

**有公司后：做企业和国内全渠道**
1. 办 ICP 证，国内收费托管服务合规化；开微信、支付宝商户号。
2. 商业支持合同、团队私有插件源。
3. 插件市场有了交易量再考虑分成（行业常见 15% [56]），在那之前不碰支付。

### 7. 要用户决定的事

1. 是否把「本地功能永远不锁、免费额度只增不减」写成公开承诺。
2. 支持者的价格（建议 ¥68 / $9.99 一次性）和叫法（建议「支持者」，不叫「会员」「授权」）。
3. 海外渠道选 Creem，还是 Open Collective（账目公开但费率高、打款方式未核实），还是两个都开。
4. 现在申不申请商标，用什么主体申请。
5. 要不要给新贡献加 CLA，为将来留双许可的余地。
6. 浮屿云和托管 AI 做不做、什么时候做；做之前要先改「App 里不出现购买字样」的决定。
7. 什么时候注册个体户，什么时候注册公司。
8. Microsoft Store 免费上架，还是学 Krita 在商店里卖付费版（收款配置有不确定性）。

## 详细

### 一、竞品价格（2026-12-17 查）

**刘海岛和 AI 代理伴侣**

| 产品 | 平台 | 收费方式 | 价格 | 免费部分 | 来源 |
|---|---|---|---|---|---|
| NotchNook Pro | Mac | 买断或月付 | $15（圣诞价，原价 $19）或 $3/月，2 台 | 48 小时试用 | [1] |
| NotchNook | Windows | 买断 | $9.90，2 台 | 48 小时试用 | [2] |
| Alcove | Mac | 买断 | $12.99 | 试用 | [3] |
| Vibe Island | Mac | 买断，含 1 年更新，过期仍可用 | $19.99，1 台 | 免费模式只能看当前会话、通知、用量；多会话、审批、提问作答、跳终端要付费 | [4] |
| Happy | 手机 + CLI | 开源免费；内购 Plus | Plus $19.99/月（解锁什么没写） | 全部，复用用户自己的 Claude / Codex 订阅 | [17][18] |
| Omnara | Web / iOS | 按量 | 托管机器按内存小时、托管模型按 token、积分加 5% | 连自己的机器、用自己的 Key 免费 | [19] |
| Claude Code Remote Control | 官方手机 App | 含在 Claude 付费计划里 | 不另收 | — | [20] |

结论：刘海岛的心理价位被压在 $10–20 买断；手机远控本身很难单独收费，官方和 Happy 都免费，能收钱的是托管机器、模型和中转。

**启动器和国内工具**

| 产品 | 免费层 | 付费内容 | 价格 | 来源 |
|---|---|---|---|---|
| Raycast | 核心功能、扩展全免费 | AI、云同步、无限剪贴板、主题、翻译 | Pro $10/月或 $96/年；学生 5 折 | [5] |
| Alfred | 本体免费 | Powerpack | £40 买断；£70 终身升级 | [7] |
| uTools | 7.0 起最多 10 个插件 | 插件不限、5 台同步 | ¥99/年（第三方渠道）；永久会员只限时卖：2023 年 ¥299、2024 年 ¥328 | [8][9][10] |
| Quicker | 2 台设备，动作数有上限 | 设备不限、上限放开 | ¥96/年，限时 ¥57.6 | [11] |
| Snipaste 2 | 个人永久免费 | PRO 功能、商用 | 1 台 $8.99，3 台 $19.99 | [12] |
| PixPin | 截图、OCR、录屏免费 | 截图翻译、文档识别、同步 | 价格只在客户端显示，未核实 | [13] |
| 滴答清单 | 9 个清单 | 清单不限、AI、日历视图 | ¥139/年 | [14] |
| Eagle 4 | 30 天试用 | 全功能 | ¥229 买断，承诺终身更新 | [15] |
| Paste | 7 天试用 | 全功能 | $3.99/月、$29.99/年、终身 $89.99 | [16] |

结论：截图、剪贴板、OCR 这些基础功能在国内免费已是默认，收费集中在 AI、同步、翻译。人民币锚点：买断 ¥45–229，年费 ¥96–139。

**国内用户的态度**：
- 不反感为服务器、同步、AI 这类有持续成本的东西按年付；反感「离线工具也订阅」[22]。
- 2025 年底 V2EX 出现「反而不敢买买断，怕作者跑路」；最受欢迎的是 JetBrains 式「订阅满一年送永久」；一位开发者说自家订单订阅和买断约 55:45；共识是「人品和产品性质比收费方式更重要」[21]。
- 最招恨的是先买断后改订阅、事后加限制 [8][23]。

### 二、开源项目怎么收钱

| 模式 | 案例 | 做法 | 结果 | 浮屿能不能用 |
|---|---|---|---|---|
| 卖官方安装包 | Ardour（GPL） | 源码免费，官方安装包付费，金额自选（最低价和订阅档出自旧资料，未核实） | Windows 上几乎没人自己编，付的是省事 [24][25] | 能，但浮屿已承诺免费下载，不建议收下载费 |
| 商店付费上架 | Krita（GPL） | 官网免费，Steam 和 Windows 商店收费 | 2018 年商店每周约 125 次下载、官网约 3 万次，但够养一名全职开发者；2021 年还给 5.0 涨价 [28][29] | 能；Microsoft Store 收款配置有不确定性 |
| 支持者授权 | Immich（AGPL，无 CLA） | 终身「产品密钥」，个人 25 美元、服务器约 100 美元，不付钱无任何限制 | 有人吐槽「花钱买个徽章」，但没有引发分裂；销量未公开 [30][31][32] | **最适合**，名字别叫 license |
| 改成源码可见 | Aseprite（原 GPLv2） | 2016 年改专有，作者独有版权所以能改 | 社区从最后一个 GPL 版本分出 LibreSprite，延续至今 [26][27] | **不能**，浮屿版权分散 |
| 开源核心 + 专业版 | RustDesk（AGPL） | 开源服务器免费，自建 Pro 服务器收年费（2FA、控制台、审计、LDAP） | Pro 个人 11.88 美元/月起，只能按年付 [33] | 远期，团队需求未验证 |
| 软件免费 + 托管服务 | Nabu Casa、Joplin、Obsidian | 软件免费，云同步 / 远程访问订阅 | Nabu Casa 6.5 美元/月 [35]；Joplin Basic 2.99 欧/月，涨价引发讨论 [36][37]；Obsidian Sync 4 美元/月 [38] | **适合**，对应浮屿云 |
| 赞助 / 非营利 | Ghostty、OBS、Blender | 捐款、企业赞助、财政托管 | Ghostty 交给 Hack Club，抽 7% [39]；OBS 年预算约 9.6 万美元 [40]；Blender 310 万欧元仍亏损 [41] | 能，但撑不起全职 |
| 软件免费 + AI 订阅 | Zed、Warp | 本体免费、BYOK 免费，订阅含等额 API 额度 | Zed Pro $10 含 $5 token，超出加 10% [42]；Warp Build $20 含 $20 [43] | 部分能用：浮屿不跑代理，只能卖翻译 / OCR / 问 AI 的额度 |

### 三、AI 时代还剩什么护城河

- 「代码只是入场门槛，不带来客户；壁垒是接触客户、承担风险、过安全审查、扛真实负载」[44]。
- AI 克隆能做得很像，但败在日常使用的边角和信任 [45]。
- 真实纠纷已经出现：PhotoSuite 从 Photopea 离线镜像起步换 GPL 重发，原作者在 GitHub issue 被封 [46]。说明换许可重发、同名混淆不是假想。
- 对浮屿：被分叉是常态（AGPL 只要求分叉也开源）。能保护的是**商标、官方签名包和更新通道、官方插件市场和中继、微信群和 QQ 机器人这样的社群、迭代速度**。「签名 + 自动更新 + 托管中继 + 插件市场」这一组，克隆者用 AI 一天写不出来，也很难让人放心装。

### 四、增值服务逐项

**托管中继 + 推送**

| 参照 | 价格 | 来源 |
|---|---|---|
| Happy 中继 | 免费、MIT、可自建 | [17][50] |
| ntfy | Supporter $5/月（2500 条/天）、Pro $10/月、Business $20/月 | [48] |
| Pushover | 每个平台一次性 $4.99，每月免费 1 万条 | [49] |
| RustDesk | 不卖托管，只卖自建 Pro | [33] |
| Termius | 云同步从 Pro $10/月起 | [52] |

成本：浮屿的中继按 [OFFICIAL.md](../../../packages/mobile-relay/OFFICIAL.md) 估算（非实测），1 核 1 GB 小机器约带 5000–10000 个已配对用户，人均成本是几分钱。若改用 Cloudflare Durable Objects，一个不休眠的常连对象每月约占 32 万 GB-s，接近每月 40 万 GB-s 的包含额度，超出部分每个约 4 美元/月（按官方单价自算）[51]，所以那条路必须做休眠。APNs、FCM 推送本身不收费（见 [mobile-app-accounts-and-costs.md](../platform/mobile-app-accounts-and-costs.md)）。

判断：Happy 免费，会把「手机遥控代理」的心理价位压到 0。中继单独卖难，和同步打包成浮屿云更现实。

**云同步**：海外 2.5–5 美元/月（Obsidian、Joplin、Paste）[16][36][38]，国内约 ¥99/年且同步只是会员权益之一 [9]。浮屿已有免费的 WebDAV 同步，卖点只能是「零配置、手机可用、端到端加密、历史版本」，预计转化很低。

**AI 额度：成本估算**（自算，按一次划词翻译约 500 输入 + 500 输出 token）

| 模型 | 单价（每百万 token） | 每次约 | 重度用户每月 3000 次 | 来源 |
|---|---|---|---|---|
| DeepSeek flash（高峰） | 输入 $0.3 / 输出 $1.2 | $0.00075 | 约 $2.25 | [53] |
| DeepSeek flash（非高峰） | 减半 | $0.00038 | 约 $1.1 | [53] |
| Gemini 2.5 Flash-Lite | 输入 $0.10 / 输出 $0.40 | $0.00025 | 约 $0.75 | [54] |
| 通义 qwen-mt-flash | 输入 ¥0.7 / 输出 ¥1.95 | ¥0.0013 | 约 ¥3.9 | [55] |
| 通义 qwen-vl-ocr（截图 OCR，按约 1300 token 估） | 输入 ¥0.3 / 输出 ¥0.5 | ¥0.00045/张 | 1000 张不到 ¥0.5 | [55] |

判断：普通用户的模型成本只占月费的一小部分，毛利真实；风险是少数滥用者和「问 AI」用贵模型（贵几倍）。所以按次数封顶、卖一次性次数包。语音输入（ASR）的价格没取到，未核实。BYOK 已是开发者工具的默认免费项（Zed、Warp 都是）[42][43]，「不用折腾 Key、国内直连」才是付费理由。

**插件市场**：JetBrains 抽 15%，上限 25% [56]；uTools 插件可接支付 API [57]，抽成比例说法冲突（本文笔记 15%，[plugin-developer-gap-analysis.md](../plugin/plugin-developer-gap-analysis.md) 记 30%、推广期 15%，都未核实）；Raycast 扩展全免费，平台靠 Pro 赚钱 [5]。小生态里付费插件收入很低，抽成反而带来支付、退款、税务、审核成本。插件 SDK 是 MIT，第三方作者可以自己卖闭源插件；插件和宿主之间是否构成「一个程序」看通信方式，最终由法院判断 [83]。

**团队版**：编码代理的团队管理已经被平台自带：Anthropic 的 Team / Enterprise 有消费上限、席位管理、用量分析 [58]。轻工具团队档 5–20 美元/人/月，带 AI 的 30–50 美元 [5][42][43][52]。浮屿用户以个人为主，列为远期。

### 五、许可要点

- 可以卖副本，价格不限 [81]；但不能要求「从别人那里拿到副本的人也要付钱给你」[82]。
- 只有版权人能同时以多种许可发布 [84]。浮屿没有 CLA、上游是别人的 GPL，所以不能闭源、不能卖「免 AGPL 授权」。
- 官方自己运行 `mobile-relay`（AGPL-3.0-only）时，只要线上版本和开源版一致，第 13 条的网络源码义务自然满足；若官方版有未公开的修改，也要提供源码（推断）。
- 插件 SDK（`packages/plugin-base` 等）是 MIT，对第三方闭源收费插件友好。

### 六、没查到的

- Immich、Obsidian、Nabu Casa 的支持者或订阅转化率和收入：都没公开。
- Creem 是否原生支持签发许可证密钥；Paddle 对大陆个人的实际通过率。
- 个人卖软件许可的税目归属、海外收入怎么抵免；个人能否在中国申请商标及费用。
- Microsoft Store 2026 年版协议是否仍允许免费应用跳外部付款。
- 2026 年 Apple 条款与 GPL 是否仍冲突（只有 2011 年 VLC 的旧案）。
- 浮屿自己的用户数、日活：没有统计，所以上面所有收入都无法预测。

## 来源

竞品价格与用户态度
1. [NotchNook 官网（lo.cafe）](https://lo.cafe/notchnook)
2. [NotchNook for Windows](https://notchnook.win/)
3. [Alcove 官网](https://tryalcove.com/)
4. [Vibe Island 官网](https://vibeisland.app/)
5. [Raycast 定价](https://www.raycast.com/pricing)
6. [ifun.de：Raycast 新 AI 计费惹恼用户（2026-09）](https://www.ifun.de/raycast-veraergert-nutzer-mit-neuem-ki-preismodell-288857/)
7. [Alfred 商店](https://www.alfredapp.com/shop/)
8. [V2EX t/1129804：uTools 免费用户限 10 个插件](https://www.v2ex.com/t/1129804)
9. [数码荔枝：uTools 会员（只读到搜索摘要）](https://store.lizhi.io/site/products/id/492)
10. [小众软件论坛：uTools 永久会员（只读到搜索摘要）](https://meta.appinn.net/t/topic/46995)
11. [Quicker 定价](https://getquicker.net/pricing)
12. [Snipaste 官网](https://www.snipaste.com/)
13. [PixPin 会员功能文档](https://pixpin.com/docs/start/pro-features)
14. [滴答清单高级会员](https://dida365.com/about/upgrade)
15. [Eagle 调价公告（只读到搜索摘要）](https://core.eagle.cool/blog/post/price-adjustment-notice-2024)
16. [Paste 定价](https://pasteapp.io/pricing)
17. [Happy 官网](https://happy.engineering/)
18. [Happy App Store 页面](https://apps.apple.com/us/app/happy-codex-claude-code-app/id6748571505)
19. [Omnara 定价](https://www.omnara.com/pricing)
20. [Claude Code Remote Control 文档](https://code.claude.com/docs/en/remote-control)
21. [V2EX t/1175462：现在反而不敢买买断制 app 了](https://www.v2ex.com/t/1175462)
22. [V2EX t/1213183：58 元买断的软件，希望可以终生维护（只读到搜索摘要）](https://www.v2ex.com/t/1213183)
23. [V2EX t/379671：买断改订阅（只读到搜索摘要）](https://v2ex.com/t/379671)

开源项目收费案例
24. [Ardour 下载页](https://community.ardour.org/download)
25. [Ardour 论坛：paywall 讨论](https://discourse.ardour.org/t/the-paywall-and-related-matters/105989)
26. [Wikipedia：Aseprite](https://en.wikipedia.org/wiki/Aseprite)
27. [FSF 目录：LibreSprite](https://directory.fsf.org/wiki/Libresprite)
28. [Krita：Windows Store 更新（2018）](https://krita.org/en/posts/2018/krita-in-the-windows-store-an-update/)
29. [Krita：5.0 商店涨价（2021）](https://krita.org/en/posts/2021/bumping-the-store-prices-for-krita-5-0/)
30. [Immich：product keys](https://immich.app/blog/immich-product-keys)
31. [Immich：licensing（2024）](https://immich.app/blog/2024/immich-licensing)
32. [Lemmy：Immich 授权讨论](https://lemmy.dbzer0.com/post/24284209)
33. [RustDesk 定价](https://rustdesk.com/pricing)
34. [The Register：Bitwarden 改回 GPL（2024-11-04）](https://www.theregister.com/2024/11/04/bitwarden_gpls_password_manager/)
35. [Nabu Casa 定价](https://www.nabucasa.com/pricing/)
36. [Joplin Cloud 方案](https://joplinapp.org/plans/)
37. [Joplin 论坛：Basic 涨价](https://discourse.joplinapp.org/t/increase-to-the-joplin-cloud-basic-subscription/32080)
38. [Obsidian 定价](https://obsidian.md/pricing)
39. [Mitchell Hashimoto：Ghostty 转非营利](https://mitchellh.com/writing/ghostty-non-profit)
40. [OBS Open Collective](https://opencollective.com/OBSProject)
41. [CG Press：Blender 基金会 2024 年报](https://cgpress.org/archives/blender-foundation-reports-higher-donations-but-warns-of-low-reserves-in-2024-annual-report.html)
42. [Zed 定价](https://zed.dev/pricing)
43. [Warp 定价](https://www.warp.dev/pricing)

AI 时代的护城河
44. [Lagarsoft：Vibe coding is cheap. Winning still isn't（2026-07）](https://lagarsoft.com/blog/vibe-coding-is-cheap/)
45. [DEV：People Are Vibe-Coding Clones of Every Paid App](https://dev.to/james_anderson_h/people-are-vibe-coding-clones-of-every-paid-app-what-actually-survives-38ak)
46. [DEV：Someone Cloned a Developer's Life Work With AI](https://dev.to/jamilxt/someone-cloned-a-developers-life-work-with-ai-and-sold-it-here-is-the-license-checklist-he-needed-10ko)
47. [Android Headlines：AI 克隆软件挑战 Adobe（2026-11，只读到搜索摘要）](https://www.androidheadlines.com/2026/11/ai-software-clones-challenge-adobe.html)

增值服务与成本
48. [ntfy 定价](https://ntfy.sh/#pricing)
49. [Pushover 定价](https://pushover.net/pricing)
50. [GitHub slopus/happy](https://github.com/slopus/happy)
51. [Cloudflare Durable Objects 定价](https://developers.cloudflare.com/durable-objects/platform/pricing/)
52. [Termius 定价](https://termius.com/pricing)
53. [DeepSeek API 定价](https://api-docs.deepseek.com/quick_start/pricing)
54. [Google AI Studio 定价](https://aistudio.google.com/docs/pricing)
55. [阿里云百炼模型定价](https://help.aliyun.com/zh/model-studio/model-pricing)
56. [JetBrains Marketplace 分成与费用（只读到搜索摘要）](https://plugins.jetbrains.com/docs/marketplace/revenue-sharing-and-fees.html)
57. [uTools 支付 API 文档](https://u.tools/docs/developer/api-reference/payment.html)
58. [Anthropic：Claude Code on Team and Enterprise](https://anthropic.com/news/claude-code-on-team-and-enterprise)
59. [Indie Hackers：开源商业应用实验（约 12%，个案）](https://www.indiehackers.com/post/experiment-open-sourcing-my-commercial-app-as-a-solo-dev-397967b170)
60. [Indie Hackers：641 次下载 2 单（约 0.3%，个案）](https://www.indiehackers.com/post/641-downloads-2-sales-and-i-still-dont-know-why-62522795b2)

收款、税务与商店
61. [Creem：Payouts 文档](https://docs.creem.io/merchant-of-record/finance/payouts)
62. [Creem：收款账户](https://docs.creem.io/merchant-of-record/finance/payout-accounts)
63. [Paddle 定价](https://paddle.com/pricing)
64. [Paddle：账户验证（只读到搜索摘要）](https://paddle.com/support/what-is-account-verification)
65. [Lemon Squeezy：2026 update](https://www.lemonsqueezy.com/blog/2026-update)
66. [Polar：支持的国家](https://polar.sh/docs/merchant-of-record/supported-countries)
67. [GitHub Docs：About GitHub Sponsors](https://docs.github.com/en/sponsors/getting-started-with-github-sponsors/about-github-sponsors)
68. [Open Collective：托管方费率方案](https://blog.opencollective.com/new-host-plans)
69. [PayPal 中国费率表](https://www.paypal.com/cn/webapps/mpp/paypal-fees-table)
70. [Ko-fi：支付方式](https://help.ko-fi.com/hc/en-us/articles/24482435253661-What-payment-methods-are-available-on-Ko-fi)
71. [爱发电创作者 FAQ](https://guide.afdian.com/faq/faq-for-creators)
72. [爱发电开发者 API 与 Webhook](https://guide.afdian.com/creator/developer)
73. [Quasa：爱发电与 Patreon 抽成对比（二手）](https://quasa.io/zh/media/aifadian-haishi-patreon-di-choucheng-he-zidongxufei-buneng-tongshi-na)
74. [面包多 App Store 页面（自述）](https://apps.apple.com/cn/app/1574811252)
75. [澎湃新闻：个人收款码新规](https://www.thepaper.cn/newsDetail_forward_15565707)
76. [新浪财经：个人收款码收经营款被追缴（2026-04-21）](https://finance.sina.cn/2026-04-21/detail-inhvhrra4856236.d.html)
77. [江苏省税务局：劳务报酬与经营所得的界定（2026-07-29）](https://jiangsu.chinatax.gov.cn/art/2026/7/29/art_9047_1766542.html)
78. [Windows Developer Blog：个人开发者免费注册（2025-09-10）](https://blogs.windows.com/windowsdeveloper/2025/09/10/free-developer-registration-for-individual-developers-on-microsoft-store/)
79. [Windows Blog：Building a new, open Microsoft Store（2021-06-24）](https://blogs.windows.com/windowsExperience/2021/06/24/building-a-new-open-microsoft-store-on-windows-11/)
80. [Microsoft Q&A：税务资料找不到中国](https://learn.microsoft.com/en-us/answers/questions/5770026/editing-tax-profile-forced-me-to-vat-but-i-am-on-c)

许可与商标
81. [GPL FAQ：GPL 允许收钱吗](https://www.gnu.org/licenses/gpl-faq.html#DoesTheGPLAllowMoney)
82. [GPL FAQ：能否要求别人付费](https://www.gnu.org/licenses/gpl-faq.html#DoesTheGPLAllowRequireFee)
83. [GPL FAQ：插件](https://www.gnu.org/licenses/gpl-faq.html#GPLPlugins)
84. [GPL FAQ：同时以 GPL 和其他许可发布](https://www.gnu.org/licenses/gpl-faq.html#ReleaseUnderGPLAndNF)
85. [GNU AGPLv3 全文](https://www.gnu.org/licenses/agpl-3.0.html)
86. [Mozilla 分发政策](https://www.mozilla.org/en-US/about/partnerships/distribution/)
87. [Computerworld：GPLv2 让 VLC 下架 App Store](https://www.computerworld.com/article/1347653/gplv2-blocks-vlc-from-apple-s-app-store.html)
88. [Immich joins FUTO](https://immich.app/blog/immich-joins-futo)
89. [Justia：FUTO Holdings 商标记录](https://trademark.justia.com/owners/futo-holdings-inc-5533362)
