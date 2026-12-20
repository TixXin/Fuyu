# 手机远控 App：开发者账号、上架、推送、会员收费与托管中继的准备清单

> 日期：2026-12-10。问题：浮屿手机远控 App（`src/mobile`，Expo SDK 58，标识 `com.tixxin.fuyu.mobile`）要做「官方托管中继、会员收费、离线推送、上架 App Store 和安卓商店」，用户本人要先办哪些账号和资质、各要花多少钱、要多久；按个人、个体工商户、有限公司三种身份分开写。范围：Apple Developer / App Store Connect 官方文档与新闻，Google Play 帮助中心、Android 开发者验证指南，Expo 价格页与文档，华为 / 小米 / OPPO / vivo / 荣耀 / 应用宝开发者文档（多为前端渲染，部分只能读到搜索引擎片段），工信部与各地通管局文件，中国版权保护中心，腾讯云 / 阿里云备案与 EdgeOne 文档，极光、个推、腾讯云推送、阿里云 EMAS，微信支付、支付宝开放平台，Paddle / Stripe / Lemon Squeezy；以及 npm 上的 Expo 推送插件。相关：[E113.6](../../tasks/0-archive/E/E113.6.md)（手机 App）、[E113.4](../../tasks/0-archive/E/E113.4.md)（中继）、PRD [模块 M3](../../architecture/native-bridge-and-multishell-prd.md)、[中继 README](../../../packages/mobile-relay/README.md)。

本次只读网页：没有注册任何账号、没有付款、没有填任何表。所有价格和规则都以 2026-12-10 查到的为准，会变；「未核实」表示没找到可靠原文，不能当事实用。「二手」表示来自博客、经验帖或云厂商对别家规则的转述。

## 结论

1. **先定身份，再办任何东西。** 软著、App 备案、商店账号、支付商户号都要和同一个主体对得上（vivo 明确要求资质由本人持有、不接受授权），中途换主体要把这几样全部重办或过户。这是用户要先做的决定，见文末「要用户决定的事」。
2. **苹果对三种身份只分两条路。** Apple 原文：独资企业 / 一人公司必须以个人身份加入；组织注册要求法人实体和 D-U-N-S。按此推断**个体工商户在苹果那里只能走个人**（Apple 没点名个体户，未核实）。所以个体户相比个人，在苹果侧没有任何好处，好处在国内支付和部分商店。
3. **中国区 iOS 卖会员只能用苹果内购。** 2026-03-15 起中国区佣金降为标准 25%、小型企业计划 12%。不能在 App 里引导去微信 / 支付宝 / 网页付款。网页或桌面端买的会员可以在 App 里用，但 App 里也必须同时卖同样的内购商品（3.1.3(b)）。
4. **国内安卓的离线推送是最大的门槛。** FCM 和 Expo 推送在没有 GMS 的国行手机上收不到。厂商通道里只有华为（和魅族）个人账号能用且不用先上架；小米、OPPO、vivo 要企业账号并先在自家商店上架；荣耀要企业账号。也就是说：**个人身份下，国内安卓只能保证华为系手机离线可达**，其他品牌只能靠 App 在前台 / 保活时的长连接。
5. **国内安卓商店：个人能上的只有华为、vivo、应用宝**（OPPO 2025-10 宣布向个人开放，落地未核实；小米明确不收个人；荣耀未核实）。每家都要 App 备案，大多要软著或 APP 电子版权证书。软著官费 0 元，但法定审查 60 日，是整条链里最慢的一步。
6. **收费的官方中继，最稳妥的合规路径需要有限公司。** 有偿提供互联网信息服务属「经营性」，要增值电信业务经营许可证（ICP 证），申请人必须是公司、省内经营注册资本不低于 100 万元；个人和个体户都申请不了。中继到底算不算 B25 信息服务没有主管部门的明确答复，现实中很多小开发者只做非经营性备案、靠商店内购收费，**这是灰色地带，不是合规结论**，建议向所在省通管局要书面答复。
7. **构建和推送本身几乎不花钱。** EAS 免费档每月 15 次 iOS + 15 次安卓云构建；`eas build --local` 或 prebuild 后用 Xcode / Gradle 本地出包不用付费。APNs、FCM、各厂商推送都不收费；极光免费版额度对远控审批足够。

**建议路线（供用户拍板）**：先以**个人**身份开跑，把能不靠公司做的都做掉——苹果个人账号、App 备案（个人）、软著（个人）、Google Play 个人账号和 12 人 14 天封闭测试、华为 / vivo / 应用宝上架、华为推送 + 极光。iOS 会员走苹果内购（全身份都一样）。官方中继先免费或只在 iOS / Play 内购里收费，同时去省通管局问清楚是否需要 ICP 证。等国内安卓收费、小米 / OPPO / vivo 推送真的成为瓶颈，再注册**有限公司**一次性解决（个体户只解决了微信 / 支付宝商户号和部分商店，解决不了苹果组织账号和 ICP 证，性价比低）。这条路的代价是：以后转公司时，软著、App 备案、商店账号都要按新主体重办或过户。如果已经确定要长期商业化，直接注册有限公司可以省掉这次重办。

## 按身份对比

| | 个人 | 个体工商户 | 有限公司 |
|---|---|---|---|
| **App Store** | 能。个人账号，卖家名显示本人法定姓名 | 能，但只能按个人账号（推断），卖家名仍是本人姓名 | 能。组织账号，要 D-U-N-S、组织域名邮箱和公开网站；中国区产品页自动显示中文公司名和统一社会信用代码 |
| **Google Play** | 能。要先 12 人连续 14 天封闭测试；开始收款后公开完整地址 | 账号类型怎么选未核实；没有 D-U-N-S 就只能按个人 | 能。组织账号要 D-U-N-S，免封闭测试 |
| **国内安卓商店** | 华为、vivo、应用宝；OPPO 待确认；小米不行；荣耀未核实 | 比个人多出的商店未核实（小米个体户能否注册未核实） | 全部可以 |
| **离线推送（国内安卓）** | 只有华为（和魅族）个人账号能用正式通道 | 同个人（厂商要「企业账号」，个体户算不算未核实） | 全部厂商通道可申请（小米 / OPPO / vivo 还要先上架） |
| **会员收费** | iOS 苹果内购、海外 Play 结算可以；微信 / 支付宝 App 支付不行 | 同左，另外能开微信 / 支付宝商户号（可用法人个人卡结算） | 全部可以 |
| **官方中继收费（ICP 证）** | 申请不了；只能非经营性备案（灰色地带） | 申请不了 | 能申请，省内注册资本 ≥100 万元，官费 0，法定 60 日 |
| **一次性花费** | Play US$25；软著代办加急约 600 元起（自己办 0 元） | 同左；个体户登记官费未核实（通常免费） | 同左；公司注册与刻章、开户等费用未核实；D-U-N-S 免费 |
| **每年花费** | 苹果 ¥688；备案用服务器（包年包月 ≥3 个月）；EdgeOne 个人版 29.9 元/月（可选） | 同左；记账报税费用未核实 | 同左；代理记账等费用未核实 |
| **到能上架大概要多久** | iOS：苹果账号 1–2 天（经验值，未核实）+ App 备案 ≤20 个工作日 → 约 3–5 周。Play：约 3 周（含 14 天测试）。国内安卓：卡在软著，官方 60 日 → 约 2–3 个月，代办加急约 1 个月 | 个体户登记约 1–3 个工作日（未核实），其余同个人 | 公司注册时间未核实；D-U-N-S 最多 5+2 个工作日；其余同个人；ICP 证另需最多 60 日 |

## 先后顺序

审核最慢、被别的步骤依赖的放前面：

1. **定身份**（用户决定）。所有材料都挂在这个主体上。
2. **软著**（最慢，60 日）：只有国内安卓商店要。主体定了就可以马上申请；软件名称要和将来上架的应用名一致（vivo 要求名称一致、一份软著不能用于多个应用）。不想等可以改办「APP 电子版权证书」（约 600 元、约 15 个工作日，二手），小米、vivo、荣耀接受它作替代，华为和应用宝是否接受未核实。
3. **苹果开发者账号**：个人当天到几天；公司先办 D-U-N-S（免费，最多 5+2 个工作日）。App 备案时 iOS 版要填 Bundle ID 和签名证书的公钥、SHA-1，所以要先有苹果账号和发布证书。
4. **App 备案**（≤20 个工作日）：在国内服务器所属的接入商系统里办，iOS 和安卓可以同一单报。需要先有包年包月满 3 个月的服务器。
5. **Google Play 个人账号**：越早注册越早开始 14 天封闭测试；国内用户用不上 Play，主要为海外用户，可以和 3、4 并行。
6. **国内安卓商店**：拿到软著和备案号后提交，各家审核另算。
7. **推送**：华为推送和极光现在就能办（华为个人账号、不用上架）；小米 / OPPO / vivo 推送要等企业账号并上架后再申请，同时申请「私信 / 通讯与服务 / 系统消息」分类。
8. **可以先不办**：有限公司、ICP 证、微信 / 支付宝商户号、Paddle、EAS 付费档、EdgeOne 付费档。

## 要用户本人去办的事与要准备的材料

这些都涉及实名、付款、签约或银行账户，只能用户本人办：

| 事项 | 用户要准备 |
|---|---|
| 苹果开发者账号 | 开了双重认证的 Apple 账户；中国大陆在 Apple Developer App 里实名：姓名、身份证号、手机号、自拍（同一台设备全程）；付 ¥688/年（App 内；网页注册要能扣美元的本人信用卡）。公司另需 D-U-N-S、组织域名邮箱、公开网站、签约权 |
| 苹果收款 | 账户持有人签《付费 App 协议》（签了不能撤销）；本人（或公司）名下银行账户；填美国税表（个人一般是 W-8BEN）；加入小型企业计划要账户持有人报名 |
| APNs 密钥 | 账户持有人或管理员在开发者网站创建 .p8 密钥，只能下载一次，要交给中继推送服务保管 |
| Google Play | 付 US$25；政府证件、信用卡；个人账号用 Play Console 手机 App 验证安卓设备；找 12 名测试者连续 14 天 |
| 软著 | 中国版权保护中心实名账号；软件名称、版本、源代码和说明书按要求截取；或付费找代办 |
| App 备案 | 身份证（或营业执照）、手机号接收工信部 12381 短信（24 小时内核验）、部分省份要求本省户籍；国内包年包月服务器；可能要人脸核验 |
| 国内商店 | 各家实名（华为个人 / 企业选定后不能改）；华为个人开发者承诺函；软著或电子版权证书；备案号；隐私政策（开发者名称要和上架主体一致） |
| 厂商推送 | 各家开发者账号；消息分类申请材料（场景说明、样例文案），小米要登记私信模板、vivo 要登记系统消息模板 |
| 个体户 / 公司 | 当地市场监管局登记（身份证、经营场所或平台网络经营地址）；公司还要对公账户、记账报税 |
| 微信 / 支付宝商户号 | 营业执照、法人身份证、对公账户或法人个人银行卡；微信 App 支付还要开放平台认证（约 300 元/年，二手） |

另外两件不是办账号、但要用户确认的事：

- 现有国内服务器和 `tix.xin` 域名有没有 ICP 备案、备案主体是谁、接入商是谁。App 备案要在服务器所在的接入商系统里办，主体要和 App 一致。
- 苹果中国区新增的合规声明里有「端到端加密即时通讯」一项（现有 App 2027-01-31 前要完成核验）。远控 App 有端到端加密、也能给 AI 会话发回复，算不算即时通讯要用户判断怎么申报。

## 详细

### 1. 苹果

**年费与注册**
- 官方 99 美元/年。https://developer.apple.com/support/purchase-activation/
- 中国大陆个人、独资企业 / 一人公司可在 Apple Developer App 注册，按钮写「以每年 ¥688 续订」，自动续订；不能用 Apple 账户余额（含礼品卡）付；取消不退当年费用。https://developer.apple.com/cn/help/account/membership/enrolling-in-the-app/
- 网页注册要用能按美元扣款的信用卡，个人必须用本人的卡。https://developer.apple.com/support/purchase-activation/ 。能否用支付宝 / 微信付：未核实。
- 个人：双重认证、成年、法定姓名，卖家名是本人姓名。https://developer.apple.com/cn/programs/enroll/
- 中国大陆实名：姓名、身份证号、手机号、自拍，由中国金融认证中心（CFCA）核验。https://developer.apple.com/cn/support/identity-verification/
- 组织：必须是能签合同的法人实体，不接受 DBA、商号、分公司；要 D-U-N-S、组织域名邮箱、公开网站、签约权。https://developer.apple.com/cn/programs/enroll/
- 「如果你是独资企业/一人公司，则你必须以个人身份加入」。https://developer.apple.com/cn/support/enrollment/ 、https://developer.apple.com/cn/help/account/membership/D-U-N-S/ 。中文「一人公司」是否包括一人有限责任公司有歧义，未核实；一人有限公司在法律上是法人，理论上能走组织注册。
- D-U-N-S：先用 https://developer.apple.com/enroll/duns-lookup/ 查，没有就向邓白氏免费申请，最多 5 个工作日，再最多 2 个工作日同步给苹果，加急不会更快。https://developer.apple.com/cn/help/account/membership/D-U-N-S/
- 注册审核没有官方时长（未核实）；付款后 24 小时内没收到确认要联系苹果。https://developer.apple.com/cn/support/enrollment/
- 会费豁免只给非营利、教育、政府机构，且不能卖数字商品，本项目用不上。https://developer.apple.com/cn/support/fee-waiver/

**中国区合规**
- App Store Connect 要填 ICP 备案号，App 名称等要和工信部备案一致。https://developer.apple.com/help/app-store-connect/reference/app-information/app-and-compliance-information
- 中国大陆组织开发者的产品页会自动显示中文公司名和统一社会信用代码（《反电信网络诈骗法》）；提供 AI 生成内容或端到端加密即时通讯的 App 要填合规声明，现有 App 2027-01-31 前要通过核验，否则只在其他地区上架。https://developer.apple.com/help/app-store-connect/manage-compliance-information/view-mainland-china-compliance-information
- 游戏版号只管游戏，本 App 不涉及。

**APNs**
- .p8 密钥（基于令牌）：一把密钥可推多个 App、可给多台服务器用；ES256 签名，令牌 20–60 分钟刷新一次；团队级密钥每个环境最多 2 把；只有账户持有人或管理员能创建，只能下载一次。https://developer.apple.com/documentation/usernotifications/establishing-a-token-based-connection-to-apns 、https://developer.apple.com/help/account/keys/create-a-private-key/
- .p12 证书：一个 App 一张，一年到期。https://developer.apple.com/documentation/usernotifications/establishing-a-certificate-based-connection-to-apns
- 建议用 .p8。APNs 不单独收费；需要付费会员是业界共识，官方能力对照表没读到，未核实。

**内购与佣金**
- 中国区 2026-03-15 起：标准佣金 30% → 25%；小型企业计划、小程序合作伙伴计划、自动续期订阅第二年起 15% → 12%；不用重签条款；没有开放外部支付。https://developer.apple.com/cn/news/?id=dadukodv
- 小型企业计划：上一年和本年净收入都不超过 100 万美元（含关联账户），新开发者也符合；账户持有人报名，批准后下一个财务月起生效。https://developer.apple.com/cn/app-store/small-business-program/
- 订阅通用规则页仍写首年 70% / 满一年 85%（未反映中国区新费率）。https://developer.apple.com/cn/app-store/subscriptions/
- 审核指南 3.1.1：解锁功能（含订阅）必须用内购，不能用 license key；美国以外的店面不能放引导去外部购买的按钮、链接或文案。3.1.3(a) 阅读器、3.1.3(f) 免费配套 App 的豁免都不适用于远控工具。3.1.3(b) 多平台服务：别处买的可以在 App 里用，但 App 里也要以内购提供。https://developer.apple.com/app-store/review/guidelines/
- 美国区 2025-05 起允许外链购买；外链佣金费率还在诉讼中，最高法院 2027-01-11 开庭。https://www.macrumors.com/2025/12/11/apple-app-store-fees-external-payment-links/ 、https://appleinsider.com/articles/26/08/13/apples-latest-commission-rates-for-external-app-store-purchases-havent-satisfied-epic 。对中国区无影响。

**收款**
- 账户持有人签《付费 App 协议》，签后不能撤销。https://developer.apple.com/cn/help/app-store-connect/manage-agreements/sign-and-update-agreements/
- 银行账户要在注册者（个人或法人）本人名下，中国大陆用 CNAPS 代码，信息要与银行记录一致。https://developer.apple.com/cn/help/app-store-connect/manage-banking-information/enter-banking-information/
- 都要填美国税表（W-8BEN 等）。https://developer.apple.com/cn/help/app-store-connect/manage-tax-information/provide-tax-information/
- 个人收到这笔境外收入后的国内纳税、结汇：未核实。

### 2. Google Play

- 注册费 US$25 一次性；可能要政府证件和信用卡；个人账号要用 Play Console App 验证安卓设备。https://support.google.com/googleplay/android-developer/answer/6112435
- 个人和组织账号功能相同；金融、健康、VPN、政府类必须组织账号。https://support.google.com/googleplay/android-developer/answer/13634885
- 组织账号必须有 D-U-N-S（免费）。个人账号会公开法定姓名、国家、邮箱，**开始收款后还会公开完整地址**。https://support.google.com/googleplay/android-developer/answer/13628312
- 中国在开发者注册和商家账号支持地区里，结算币种 USD。https://support.google.com/googleplay/android-developer/answer/9306917 。2014 年起中国开发者能卖付费应用和订阅、美元电汇入境。https://android-developers.googleblog.com/2014/11/chinese-developers-can-now-offer-paid.html 。现在的收款细节：未核实。
- 2023-11-13 后创建的个人账号：上线前封闭测试至少 **12 名**测试者、连续 **14 天**（最初是 20 人）；组织账号不需要。https://support.google.com/googleplay/android-developer/answer/14151465
- Android 开发者验证：2026-09-30 起先在印尼、新加坡、泰国（开发者指南另列巴西）执行，2027 年扩到全球；首批验证 Google Play、荣耀、OPPO、三星、传音、vivo、小米的安装；只在 Play 上架时自动用 Play 账号登记。中国大陆不在 2026 名单里；无 GMS 的国行机受不受影响未核实。https://developer.android.com/developer-verification/guides 、https://support.google.com/android-developer-console/answer/16561738
- 服务费：自动续订订阅 15%；其他交易每年前 100 万美元 15%、之后 30%。https://support.google.com/googleplay/android-developer/answer/112622 。新费率（订阅 10% + 5% 结算费）在「其他地区」2027-09-30 才生效。https://support.google.com/googleplay/android-developer/answer/16954621 。用户自选结算试点不含中国，且要企业身份。https://support.google.com/googleplay/android-developer/answer/12570971
- FCM 免费，但要求设备装有 Google Play 商店。https://firebase.google.com/pricing 、https://firebase.google.com/docs/cloud-messaging/android/client

### 3. 国内安卓商店

| 商店 | 个人 | 软著 | App 备案 | 来源 |
|---|---|---|---|---|
| 华为 | 可以；个人 / 企业选定后不能改（二手）；个人交承诺函；金融、医疗、需敏感信息的应用不能由个人提交 | 安卓版要不要未核实，经验帖说法矛盾 | 要 | https://developer.huawei.com/consumer/cn/doc/app/80301 、https://developer.huawei.com/consumer/cn/doc/app/50104 （搜索片段）、https://sspai.com/post/112884 、https://juejin.cn/post/7668704642684387368 |
| 小米 | **不接受个人**（2024-09-24）；企业要营业执照和法大大实名 | 软著 / APP 电子版权证书 / 软著认证证书三选一（2026-01-30） | 要 | https://dev.mi.com/xiaomihyperos/documentation/detail?pId=1731 、https://dev.mi.com/xiaomihyperos/documentation/detail?pId=1145 、https://dev.mi.com/xiaomihyperos/documentation/detail?pId=2251 |
| OPPO | 2025-10-15 宣布向个人开放上传，计划 2025-12 底；落地未核实，2026-08 经验帖仍说要企业 | 未核实 | 要 | https://www.oppo.com/cn/newsroom/press/539/ |
| vivo | 可以；资质须本人持有，不接受授权；金融、医疗、需敏感信息的不支持个人 | 名称须与应用名一致，一份不能多用；电子版权证书可替代 | 要；2024 年清理 7000 多款未备案应用 | https://dev.vivo.com.cn/documentCenter/doc/12 （搜索片段）、https://www.ithome.com/0/759/797.htm |
| 荣耀 | 未核实（协议写了个人和法人，论坛回复要营业执照） | 三选一（同小米，旧帖） | 要（或 ICP 证） | https://developer.honor.com/cn/forum/topicdetail/topicid-3584096666189824 |
| 应用宝 | 可以，18 岁以上个人人脸识别注册 | 官方未核实，教程说强制 | 2023-09-01 后新增须先备案 | https://app.open.qq.com/p/developer/reg 、https://app.open.qq.com/p/home 、https://aiflutter.com/docs/zh/guide/yingyongbao-account.html |

- 注册费：华为 0 元（二手），其他家未核实。
- 「有付费功能就必须公司账号」：六家都没找到明文，未核实。风险点在华为、vivo 的「需要获取用户敏感信息的应用不支持个人」——远控 App 会不会被审核员这么认定，要提交了才知道（分析）。
- 非游戏 App 在国内安卓商店卖会员，能不能直接接微信 / 支付宝、要不要走商店支付分成：没找到任何一家的官方条款，未核实。游戏联运历来 5:5。https://www.jiemian.com/article/7244766.html 。鸿蒙原生应用有经验帖称个人只能用华为 IAP Kit（未核实）。https://juejin.cn/post/7489315969318961163

**软著**
- 个人可以申请，中国版权保护中心网上办理：实名、在线填报、受理、审查、下载电子证书。https://www.ccopyright.com.cn/index.php?optionid=1079
- 官费 0 元（在停征的涉企行政事业性收费清单里）。https://www.ndrc.gov.cn/xwdt/ztzl/gbmjcbzc/czb/201807/t20180704_1209082_ext.html
- 法定时限：受理后 60 日内审查完；要补正的有 30 日补正期。https://www.ccopyright.com.cn/index.php?optionid=1084 。实际常要 60–75 个工作日、加急 20–30 个工作日的说法未核实。
- 代办：加急约 600 元到几千元、约一个月拿证（市场价，二手）。https://juejin.cn/post/7668704642684387368 、https://www.huichenglawyer.com/pufaku/206572.html
- APP 电子版权认证证书：约 600 元、约 15 个工作日（二手），不等于软著，但小米、vivo、荣耀接受。

**App 备案**
- 依据工信部信管〔2023〕105 号：未备案不得从事 App 互联网信息服务，分发平台不得为未备案 App 提供服务；「组织或个人」都可以是主办者；由接入商或分发平台代提交，管局 20 个工作日内备案；新闻、出版、药品、文化、广电、网游等要先拿前置审批（远控工具不在其中）。https://www.gov.cn/zhengce/zhengceku/202308/content_6897341.htm
- 腾讯云：个人和单位都可以；个人一个订单最多 1 个 App；iOS 要填 Bundle ID、公钥、证书 SHA-1；初审 1–2 个工作日，12381 短信 24 小时内核验，管局不超过 20 个工作日。https://cloud.tencent.com/document/product/243/39038 、https://cloud.tencent.com/document/product/243/18909 、https://cloud.tencent.com/document/product/243/19145 、https://cloud.tencent.com/document/product/243/13435
- 备案免费，但要有包年包月满 3 个月的服务器，按量计费的不行。https://cloud.tencent.com/document/product/243/18793 、https://cloud.tencent.com/document/faq/243/19631
- 阿里云：涉及行业或企业经营的，备案性质不能选「个人」；部分省份同一主体只能备一个网站或 App。https://help.aliyun.com/zh/icp-filing/basic-icp-service/support/basics-about-icp-filling-for-apps 、https://help.aliyun.com/zh/icp-filing/product-overview/limits
- 有省份要求个人用本省身份证、且只能做非经营性备案（黑龙江）。https://hljca.miit.gov.cn/bsfw/bszn/art/2023/art_432d08d3362c48d8904ce25923419d72.html
- 风险（分析）：带付费会员的 App 以个人主体、非经营性备案，接入商初审可能会问；如实写「工具类、无信息发布」更容易通过，但不等于收费合规。

**隐私合规**
- 工信部、网信办 2026 年仍在分批通报违规 App 和 SDK，复测不合规由分发平台下架；常见问题是隐私政策缺失、第三方 SDK 没列全、没有注销功能、同意前就收集。https://www.jswx.gov.cn/zhengce/zhifa/202603/t20260313_1315317.shtml 、https://www.jswx.gov.cn/zhengce/zhifa/202610/t20261026_1367522.shtml
- 免费自检：OPPO 隐私安全检测（基础报告免费）https://open.oppomobile.com/documentation/page/info?id=12127 ；vivo 云测 https://dev.vivo.com.cn/openability/cloudtest 。其他家未核实。没找到商店强制要第三方付费检测报告（未核实）。
- 隐私政策里的开发者名称要与上架主体一致（二手）。https://www.woshipm.com/operate/6489592.html

### 4. 离线推送

**iOS**：只走 APNs，见上。

**Expo 自带推送**：免费，每个项目每秒 600 条；安卓走 FCM，国行无 GMS 机收不到；可以用 `getDevicePushTokenAsync` 拿原生 token 交给别的服务。官方没提国内厂商通道。https://docs.expo.dev/push-notifications/faq/

**厂商通道门槛**（EngageLab / 极光海外站的转述，二手）https://www.engagelab.com/zh_CN/docs/app-push/developer-guide/client-sdk-reference/android-sdk/application-guide-for-manufacturer-channel-parameters

| 厂商 | 账号 | 要先在该商店上架 | 未上架 / 个人时 | 适合审批提醒的类别与限额 |
|---|---|---|---|---|
| 华为 | 个人可 | 否 | — | 服务与通讯类：不限量，要申请「自分类权益」，单设备单应用一天超 3000 条限流；不申请按资讯营销类，每设备每天 2 条 |
| 荣耀 | 企业 | 否 | — | 服务通讯类不限量，要申请自分类；资讯营销类每天 2 条 |
| 小米 | 企业 | 是 | 个人账号无推送权限 | 私信：不限量，要申请，类别审核 3–5 个工作日；2026 新规要求私信带审核过的模板 `mi_template_id`（生效和截止日期未核实）；什么都不申请每设备每天 1 条 |
| OPPO | 企业 | 是 | 只有测试权限，每天共 1000 条、每设备 2 条，不能用通讯与服务类 | 通讯与服务类（2024-10-25 起）：不限量，要申请 |
| vivo | 企业 | 是 | 只能给最多 20 台测试设备发 | 系统消息：每设备不限、总量为订阅数 3 倍；要审核过的模板 `vivo_template_id`，新应用 2026-10-31 起、全部 2027-04-01 起执行 |
| 魅族 | 个人可 | 否 | — | 私信不限，公信每天 3 条 |

来源：https://cloud.tencent.com/document/product/269/132302 、https://cloud.tencent.com/document/product/269/132305 、https://help.aliyun.com/document_detail/2860774.html 、https://help.aliyun.com/zh/document_detail/613940.html 、https://help.aliyun.com/document_detail/613899.html 、https://cloud.tencent.com/document/product/548/44531 、https://dev.mi.com/xiaomihyperos/documentation/detail?pId=1559 、https://docs.jiguang.cn/en/jpush/client/Android/android_channel_id 、https://docs.jiguang.cn/en/jpush/practice/vendor_classification_quota 。厂商推送都不收费（没找到收费说法，官方计费页没读到，未核实）。

「桌面 AI 代理发来的审批请求」按理属于服务通讯 / 待办提醒，不是营销（分析，各家没有原文确认）：OPPO 可对应「设备提醒」或「日程待办」，vivo 系统消息里的「待办 / 功能提醒 / 设备信息」，华为服务与通讯类下的子类（类别名未核实）。申请时写清场景并附样例文案。

**聚合推送**（聚合只帮你接通道，厂商的账号、上架、配额要求一样绕不过去）

| 服务 | 免费额度 / 价格 | 主体 | RN / Expo | 来源 |
|---|---|---|---|---|
| 极光 JPush | 免费版：100 个应用，广播每天 10 次，按 RID / 别名每天 200 万条，别名最多绑 10 台；先走极光自有通道、离线转厂商；「厂商通道优先」要高级版，价格询价 | 企业认证要求未核实 | 官方 `jpush-react-native` 3.4.0（2026-12-04）自带 Expo 配置插件，支持小米、华为、荣耀、OPPO、vivo、魅族、FCM，文档称在 Expo 58.1.1 / RN 0.88.1 上做过双端构建验证；国内品牌机离线送达和生产 APNs 文档自己写「待实测」；不支持 Expo Go | https://www.jiguang.cn/push 、https://github.com/jpush/jpush-react-native |
| 个推 | VIP 按时长和日联网设备峰值计价，未公开；新人 30 天免费 VIP；免费版限额未核实 | 个人实名或企业都可 | `react-native-getui` 1.1.56（2026-07），无官方 Expo 插件 | https://docs.getui.com/getui/billing/guide/ 、https://docs.getui.com/getui/start/devcenter/ 、https://github.com/GetuiLaboratory/react-native-getui |
| 腾讯云推送服务 Push | 免费版：每秒 30 个用户，只触达 7 天内活跃的离线用户；标准版 999 元/月（促销价）含 1 万 DAU | 未核实 | 未查 | https://cloud.tencent.com/product/push |
| 阿里云 EMAS 推送 | 每应用每月 5 万计费设备免费，超出 0.06 元/设备 | 未核实 | 未查 | https://help.aliyun.com/document_detail/35315.html |
| 腾讯 TPNS | 国际站 2024-03-31 停售；国内站未核实 | — | — | https://www.tencentcloud.com/document/product/1024/58580 |

社区 Expo 插件 `mx-jpush-expo` 1.4.0 只写到 SDK 57、锁旧版 jpush；`jpush-expo-config-plugin` 已废弃。https://github.com/konodioda727/JPush-Expo

**对本项目代码的影响**：中继的 `/v1/wake` 现在只认 `apns | fcm | webpush`（见 [中继 README](../../../packages/mobile-relay/README.md)），接国内安卓要么加 `jpush` 这一类平台，要么由推送 Webhook 背后的网关统一转极光。手机端目前没有装 `expo-notifications`，也还没有 `eas.json`。

### 5. 会员收费

- **iOS**：只能苹果内购，见第 1 节。
- **Google Play**：Play 结算，订阅 15%，见第 2 节。
- **微信支付 App 支付**：主体只列了个体工商户、企业、机关事业单位、社会团体等，**没有个人**；个体户要营业执照、法人身份证、对公账户或法人个人银行卡；App 要在微信开放平台完成认证（约 300 元/年，个人主体一般做不了，二手 https://www.v2ex.com/t/470901 ）；申请免费，费率一般 0.6%–1%，审核 1–2 个工作日。https://pay.weixin.qq.com/static/applyment_guide/applyment_detail_app.shtml
- **支付宝 App 支付**：企业和个体户，账户名与营业执照一致；签约要提供已上架的应用或 Demo；费率一般 0.6%，特殊行业 1%（页面是前端渲染，只读到搜索摘要）。https://opendocs.alipay.com/open/203/105288 。当面付是否对纯个人开放：未核实。
- **网页收费绕开商店抽成**：可以在官网或桌面端卖，用户登录后在 App 里用（3.1.3(b)），但 iOS App 里必须同时上架同样的内购，且中国区 App 里不能提网页更便宜或放链接。网页代收方面：
  - Paddle 不在「不支持卖家所在地」名单里列中国，并有面向中国 SaaS 的页面；费率 5% + 0.50 美元/笔；中国个人能否开户、怎么提现未核实。https://www.paddle.com/help/start/intro-to-paddle/which-countries-are-supported-by-paddle 、https://www.paddle.com/billing/china 、https://www.paddle.com/pricing
  - Lemon Squeezy 已停新注册、2027-03-31 关闭，不考虑。https://www.lemonsqueezy.com/blog/2026-update
  - Stripe 不支持中国大陆主体开户。https://stripe.com/global
- **个体工商户**：《个体工商户登记管理规定》（总局令第 103 号）2025-07-15 施行，可只在网上经营、登记平台网络经营地址，以后可直接变更转为企业。https://www.news.cn/fortune/20250614/181ba8c8769e43cd9ca2d4e6af7f62bc/c.html 。登记全程电子化（北京指南）。https://scjgj.beijing.gov.cn/bsfw/bgxz/bgdjzc/gzd/gtgshgzd/202604/P020260430369549914791.pdf 。「免费、1–3 个工作日」没有统一官方原文，未核实。
- **税（小规模纳税人，执行到 2027-12-31）**：月销售额 10 万元以下免增值税（按季 30 万）https://www.news.cn/fortune/20260201/40a82a58f02c4c21b3de3a16f1ab9d32/c.html ；3% 征收率减按 1% https://www.gov.cn/zhengce/zhengceku/202308/content_6896379.htm ；个体户年应纳税所得额 200 万元以内个税减半 https://jiangsu.chinatax.gov.cn/art/2023/8/2/art_8349_429588.html 。
- 对公账户：银行对小微企业和个体户减免开户费、账户管理费（例：建行延到 2027-09-30）。https://gold1.ccb.com/xm/cn/fhgg/upload//20230807_1691392682/20241119114937326034.pdf

### 6. 官方托管中继

- 《互联网信息服务管理办法》：经营性互联网信息服务指「通过互联网向上网用户有偿提供信息或者网页制作等服务活动」，实行许可制；非经营性实行备案制。https://www.cac.gov.cn/2000-09/30/c_126193701.htm
- 《电信业务经营许可管理办法》（2017）第六条：经营者须为依法设立的公司；省内经营注册资本最低 100 万元，跨省或全国 1000 万元。是否要实缴未核实。https://zh.wikisource.org/zh-hans/电信业务经营许可管理办法_(2017年)
- 省通管局办理不收费，法定办结时限 60 日。https://hca.miit.gov.cn/bsfw/bszn/art/2020/art_568c221fda5f48ff8c45a8dd525ea0ea.html
- 分析（非官方结论）：中继只转发用户自己设备之间的密文，不向用户「提供信息」，算 B25 信息服务、B21 在线数据处理与交易处理还是 B11 互联网数据中心，没找到主管部门答复。最保守的理解是收费即「经营性」。现实中很多小开发者只做非经营性备案、靠商店内购或第三方支付收费，查处力度和商店是否索要许可证未核实。商店严查许可证的主要是社区、私信、信息发布类（二手）。https://www.woshipm.com/operate/6489592.html
- **EdgeOne**：加速区域含中国大陆的域名必须有 ICP 备案，未备案只能选「全球（不含中国大陆）」；备案失效会停止加速。https://cloud.tencent.com/document/product/1552/110835 。套餐（2026-11-26 页面）：免费版 0 元（限量内测，**不支持 WebSocket**）、个人版 29.9 元/月（含 50 GB 流量、300 万次请求，二手）、基础版 399 元/月、标准版 3800 元/月；WebSocket 从个人版起、最长超时 300 秒；四层代理只有企业版。各档能否选中国大陆可用区未核实。https://cloud.tencent.com/document/product/1552/94165 。中继是长连接 WebSocket，免费版用不了。

### 7. EAS 与本地构建

| 档位 | 月费 | 构建 | EAS Update 月活 |
|---|---|---|---|
| Free | 0 | 每月最多 15 次安卓 + 15 次 iOS，低优先级排队 | 1,000 |
| Starter | US$19 + 超额 | 含 US$45 用量额度，高优先级 | 3,000 |
| Production | US$199 + 超额 | 含 US$225 额度 | 50,000 |
| Enterprise | 起价 US$1,000 | 定制 | 定制 |

来源：https://expo.dev/pricing

- `eas build --local`：只要 `eas login`，文档没说收费；一次一个平台、不支持缓存和 Secret 环境变量、不支持 Windows。https://docs.expo.dev/build-reference/local-builds/
- 也可以完全不用 EAS：`npx expo prebuild` 后用 Xcode 归档 iOS、用 Gradle 出安卓 AAB（仓库里已有 `src/mobile/ios` 原生工程）。
- EAS Submit 不是必需的，可以手动上传；新应用必须用 AAB。https://docs.expo.dev/submit/android/ 。Free 档能否用 Submit：未核实。
- 结论：发布阶段免费档 + 本地构建够用，不用为构建付费。

## 要用户决定的事

1. **用什么身份**：个人先开跑、以后转公司（建议），还是直接注册有限公司；个体户性价比低，除非马上要在国内安卓接微信 / 支付宝。
2. **官方中继收不收费、什么时候收**：收费前要不要先去省通管局问是否需要 ICP 证；如果要，就只能有限公司。
3. **国内安卓做到哪一步**：只上华为 / vivo / 应用宝并只保证华为系离线推送，还是为小米 / OPPO / vivo 推送注册公司。
4. **苹果「端到端加密即时通讯」合规声明怎么申报**。
5. **公开信息**：个人身份下，苹果卖家名是本人姓名，Google Play 个人账号收款后公开完整地址，能否接受。

**已定（2026-12-10，用户）**：第 1 条定为**全部用个人身份**，不注册个体户或公司；先办苹果开发者账号，按真实身份在中国大陆注册（不用美区身份），一个账号发全球，备案下来前先只上中国区以外的地区。第 2–5 条还没定。

**进度（2026-12-13）**：苹果个人开发者账号已在 2026-12-11 付费生效，本文里「先办苹果账号」的步骤都已走完。

## 来源

每条事实后已附链接，查证日期均为 2026-12-10。官方页面中前端渲染、只读到搜索摘要的已在正文标注（华为、vivo、荣耀、应用宝、支付宝部分页面）。
