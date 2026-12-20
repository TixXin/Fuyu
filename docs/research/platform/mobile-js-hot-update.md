# 手机 App JS 热更新方案评估（expo-updates 托管与自托管）

> 日期：2026-12-15。问题：浮屿手机远控 App（`src/mobile`，Expo SDK 58 / React Native 0.88，标识 `com.tixxin.fuyu.mobile`）是否要接入 JS 热更新；对比 Expo 托管（Expo Update，原 EAS Update）与自托管两条路，厘清苹果（3.3.2 / 3.3.1(B)、2.5.2、4.7）与 Google Play 政策边界、更新包签名与回滚机制、对现有端到端加密与中继架构的安全影响、成本及落地建议。范围：Apple App Review Guidelines、Apple Developer Program License Agreement、Google Play Device and Network Abuse 政策页、Expo 官方文档（`expo-updates`、Expo Update Code Signing / Rollbacks / Error Recovery / Expo Updates v1 协议规范、Expo Pricing 2026-12-15 价格页），以及 GitHub 公开自托管实现（`expo/custom-expo-updates-server`、`mercuretechnologies/xprem`、`gronxb/hot-updater`）；结合本仓库 `src/mobile/package.json`、`src/mobile/app.config.ts`、`src/mobile/src/core/androidUpdate.ts` 与 [mobile-app-accounts-and-costs.md](mobile-app-accounts-and-costs.md)。只读公开页面，不接入代码。相关任务：[E113.19.25](../../tasks/0-archive/E/E113.19.25.md)。

## 结论

1. **现阶段（首版上线与第二阶段早期）建议暂不接入 JS 热更新，先保持纯商店发版 + 安卓直装包检查。**
   - `expo-updates` 本身是原生模块，接入需重编 iOS / Android 原生包并重新送审，违背首版「原生底座一次收口」的节奏；
   - 浮屿手机端持有长期身份私钥并直接签署对电脑端的命令审批，**无端到端代码签名的 JS 热更新会直接击穿现有的端到端加密信任边界**——更新服务器一旦被攻破，攻击者可向手机注入在解密之后执行的 JS，危害远高于中继本身被攻破；
   - Expo 官方托管服务（Expo Update）把**端到端代码签名锁在 Production 档（$199/月）**，Free（$0、1K MAU 硬上限）和 Starter（$19/月、3K MAU）均不提供签名；对个人身份、中继先免费起步的浮屿性价比过低；
   - 当前发版以结构性功能补齐为主，常规 App Store 审核（通常 1–2 天）与现有安卓 GitHub Releases 检查（`src/mobile/src/core/androidUpdate.ts`）已满足需要，且避免首版踩苹果 / Play 对热更新的审核风控。
2. **未来满足触发条件时，推荐走「开源 `expo-updates` 客户端 + 自托管 Expo Updates v1 静态签名包」路线，不买 Expo Update Production 档，也不引入额外私有运行时框架。**
   - 触发条件：原生模块趋于稳定、真机用户形成一定规模、频繁出现「仅改 JS 文案 / 小修缺陷但被商店审核拖慢」的实际痛点；
   - 架构原则：**离线签名 + 静态对象存储/CDN 分发 + 与 `mobile-relay` 严格隔离**（签名私钥绝不放更新服务器或中继服务器），零 MAU 授权费且自带端到端签名校验，同时解决国内访问海外 CDN 的可达性；
   - 合规红线：热更新只做缺陷修复与兼容微调，不改变 App 主用途、不绕过内购、不在首次启动弹强制整屏更新框，并同步在隐私政策披露更新检查域名。

## 两条路对比：Expo 托管 vs 自托管

| 维度 | 路线 A：Expo Update 托管（`expo-updates` + Expo 云服务） | 路线 B：自托管（`expo-updates` + 自建 Expo Updates v1 服务 / 静态包） | 备注：第三方自托管框架（如 `hot-updater`） |
|---|---|---|---|
| **客户端底座** | 官方 `expo-updates`（SDK 58 推荐 `~58.0.23`，MIT） | 同左，官方开源 `expo-updates` 直接指向自定义 `updates.url` | 替换客户端与原生插件，脱离 Expo 官方更新协议 |
| **端到端代码签名** | **仅 Production（$199/月）及以上可用**；Free / Starter 不可用 | **免费可用**：客户端原生实现 `expo-expect-signature` / `expo-signature`（`rsa-v1_5-sha256`），离线签名后静态托管即可 | 需自行核对签名与密钥轮换机制（是否成熟需另行审计） |
| **回滚能力** | 内置 `eas update:rollback`（重发旧包或 `rollBackToEmbedded`），含控制台与指标 | 协议 v1 原生支持重发旧清单与签名 `rollBackToEmbedded` 指令；可用 `xprem` 或自写几百行边缘函数/静态清单实现 | `hot-updater` 支持控制台、回滚与 `bsdiff` 差分包 |
| **国内可达性** | 托管在海外节点（`u.expo.dev`），国内移动网络可能抖动或被限速 | 可放在已有备案域名 + 国内/全球 CDN（如 EdgeOne、OSS/COS 或 R2） | 取决于自选存储（Cloudflare / S3 等） |
| **与中继的隔离** | 托管在第三方云，需信任 Expo 账号与基础设施（无签名时风险极高） | 完全自主可控；离线签名私钥与中继、CDN 均物理隔离 | 同自托管，但引入更重的第三方服务端与原生代码依赖 |
| **费用（2026-12-15 实查）** | Free $0（1K MAU 硬上限，超限停更）；Starter $19/月（3K MAU，超量 $0.005/MAU）；Production $199/月（50K MAU，唯一含签名档） | 软件 $0；仅对象存储与 CDN 流量费（复用现有资源初期约数十元人民币/月量级） | 开源免费，仅云资源费 |
| **开发与运维成本** | 最低，一条 `eas update` 命令，官方维护兼容 | 中等：需维护发布签名脚本、清单生成、回滚脚本、证书轮换与监控；Expo 官方明确不对自定义服务端提供技术支持 | 中等：额外承担对 Expo SDK 升级的原生兼容适配风险 |

## 详细

### 1. 苹果与谷歌商店政策约束

#### 苹果：PLA 原 3.3.2（现 3.3.1(B)）、审核指南 2.5.2 与 4.7

- **开发者许可协议（PLA）原 3.3.2 / 现 3.3.1(B)「Executable Code」**：苹果在近年协议修订中将传统 3.3.2 的解释型代码条款整理进 3.3.1(B)。核心条文允许 App 下载并运行解释型代码（包括 JavaScript），但必须同时满足三项限制：
  1. **不得改变 App 的主要用途**（primary purpose），不得引入与上架宣传和过审内容不一致的功能；
  2. **不得绕过系统的代码签名、沙盒或其他安全机制**；
  3. **不得在 App Store 分发的应用内构建面向其他应用的商店或货架（storefront）**。
- **App Review Guidelines 2.5.2**：明确要求应用主体自包含于安装包内，禁止下载、安装或执行「引入或改变应用特性或功能」的代码。实务中，苹果审核对 React Native / Expo 应用的 JS 热更新采取「**允许纯 JS 修 Bug、调文案、微调界面，禁止通过热更新上线未过审的新功能、大改交互或绕过内购**」的默契尺度；一旦在审核期间或上线后被发现热更改变功能或规避规则，会直接触发 2.5.2 拒审甚至账号处罚。
- **App Review Guidelines 4.7（及 4.7.1–4.7.5）**：针对内嵌非原生编译软件（HTML5 / JS 小程序、小游戏、云游戏、聊天机器人、插件、复古模拟器）。即便未来涉及插件界面或扩展渲染，也必须满足：
  - **4.7.1**：遵守全部隐私条款（5.1）、内容审核/举报/拉黑机制，以及涉及数字商品时遵守 3.1 内购条款；
  - **4.7.2**：未经苹果事先许可，不得向这些外部软件暴露新的原生平台 API；
  - **4.7.3**：每次共享数据或隐私权限都必须取得用户明确同意；
  - **4.7.4**：提供可用软件索引、元数据与 Universal Links；
  - **4.7.5**：提供年龄分级标识与未达龄限制机制。
  - **对浮屿的含义**：浮屿自己的 JS 热更新不是「小程序平台」，不应借 4.7 兜底；但浮屿手机端已支持渲染电脑端插件卡片（声明式 JSON 卡片），只要保持**数据驱动渲染、不向手机下发任意第三方可执行 JS**，就不会触发 4.7 的整套小程序平台合规义务。若未来真允许插件向手机下发自定义脚本，将直接落入 4.7 审查范围，成本极高。

#### Google Play：Device and Network Abuse（设备与网络滥用）

- **原文规则**（Play Console Help「Device and Network Abuse」）：
  - 禁止通过 Google Play 以外的任何方式修改、替换或更新应用自身；
  - 禁止从 Google Play 以外的来源下载可执行代码（如 `.dex`、`.jar`、`.so` 文件）；
  - **解释型语言豁免**：上述限制不适用于在虚拟机或解释器中运行、仅间接访问 Android API 的代码（例如 WebView 或浏览器中的 JavaScript；React Native 的 Hermes 引擎通常按此解释型例外执行纯 JS 包）；
  - **附加红线**：运行时加载的解释型代码（JS / Python / Lua 等）不得允许潜在违反 Google Play 政策的行为，也不得引入安全漏洞。
- **实务踩坑点**：
  - 即使只下发纯 JS，如果在**刚安装首启时立刻拉取大体积包并强制重启/弹「发现新版本请立即更新」阻断弹窗**，极易被 Play 自动检测误判为「商店外自更新」；
  - 不得通过热更新下发任何 `.so` / `.dex` / 原生模块；
  - 注意与浮屿现有 `src/mobile/src/core/androidUpdate.ts` 的区分：当前 `androidUpdate.ts` 仅对非 Play 商店安装的侧载 APK 提示去 GitHub Releases 下载（已跳过 `com.android.vending` 安装来源），未来若上 Play 商店，Play 渠道包仍必须禁用 APK 自更新提示，仅可按上述解释型规则谨慎使用静默 JS 热更新。
- **国内安卓商店**：华为、vivo、应用宝等对 React Native 热更新的书面细则差异较大且部分未公开（**未核实**），若未来接入，需在上架前按各商店最新审核规范逐一确认。

### 2. 更新包签名、运行时边界与回滚机制

#### 端到端代码签名（`expo-updates`）

- **机制**：使用 `npx expo-updates codesigning:generate` 生成非对称密钥对（私钥 + 公钥 + X.509 代码签名证书）。证书（不含私钥）编入原生 App 安装包；私钥严格离线保管（本地密码管理器或 CI KMS，绝不进 Git 仓库、绝不放分发服务器）。
- **校验协议（Expo Updates v1）**：
  - 客户端每次请求清单或指令时在请求头携带 `expo-expect-signature`（Structured Field Values 字典，指定 `sig`、`keyid`、`alg="rsa-v1_5-sha256"`）；
  - 服务端在响应头返回 `expo-signature`（对清单/指令响应体原始字节的签名）；
  - 客户端原生层在解析清单、落盘资源或执行切换**之前**，用内置证书校验签名；验签失败直接整包丢弃，拒绝加载。
  - **关键事实**：Expo 官方把这项能力在托管产品（Expo Update）里划为 **Production（$199/月）及以上专属**；但在开源的 `expo-updates` 客户端和公开的 Expo Updates v1 规范中，该校验流程本身完全开源，自托管服务端只需返回合规的 `multipart/mixed` 清单与离线计算好的 `expo-signature` 头即可零费用获得同等级签名校验。
- **证书有效期与轮换**：证书有效期过长会放大私钥泄露窗口，过短则需频繁通过原生发版轮换证书（证书过期后旧原生包将无法接收新热更）。`expo-updates` 支持通过 `codeSigningMetadata` 与多证书链做平滑轮换，但仍要求提前规划。

#### 原生 ABI 隔离（`runtimeVersion`）

- 热更新只能替换 JS bundle 与图片/字体等静态资源，**不能更新任何原生代码**（iOS Swift Notification Service Extension、`react-native-quick-crypto`、语音识别、生物识别、Info.plist、Android Manifest 或新装原生依赖）。
- 必须严格绑定 `runtimeVersion`（建议用 `fingerprint` 策略或随原生依赖/配置变更手动递增），保证旧原生包绝不会拉到依赖新原生模块 API 的 JS bundle 而闪退。

#### 回滚与防变砖（Error Recovery）

- **主动回滚**：
  - 回退到历史好版本：重新发布旧版本清单（`republish`）；
  - 紧急退回原生内置包：服务端下发带签名的 `rollBackToEmbedded` 指令（指令本身同样支持 `expo-signature` 校验，防止中间人恶意强退版本）。
- **客户端自动错误恢复的边界**（Expo 官方文档明确提醒，不可当作测试替代品）：
  - 若热更包在首屏渲染完成（iOS `RCTContentDidAppearNotification` / Android `CONTENT_APPEARED`）**之前**抛出致命 JS 异常，`expo-updates` 认为尚未写入不兼容本地状态，会自动尝试回滚到上一个可用版本；
  - 若首屏已渲染过一次后再崩溃（且在首屏后 10 秒窗口内），`expo-updates` **不会自动回滚**（避免把已迁移的本地持久化数据降级弄坏），只会启动 5 秒定时器尝试向前拉取修复包；
  - 超过首屏后 10 秒才发生的崩溃，错误恢复机制完全不再接管。
- **对浮屿的工程约束**：浮屿手机端在 `SecureStore` / Keychain 存有配对表（`fuyu.paired.v2`）、身份密钥、待取消配对队列、偏好与缓存；任何可能走热更新的改动都必须保证本地存储结构**前后向兼容**（新增字段可选、不破坏旧版解析），否则即使主动回滚也会导致老包读坏数据。

### 3. 与现有端到端加密（E2EE）和中继的关系

这是浮屿评估热更新时**最容易被忽略、但最关键的安全议题**：

1. **当前信任边界**：
   - 浮屿手机端与电脑端之间采用端到端加密（`packages/mobile-client`），`mobile-relay`（含官方托管中继与自托管中继）只转发密文，看不到会话正文、文件与审批详情；APNs / FCM 推送网关也只看到固定标题与密文载荷，由手机端通知扩展用共享 Keychain 密钥解密。
   - 在这个模型下，**即使官方中继和推送网关同时被完全攻破，攻击者也无法冒充手机批准电脑上的危险命令，也无法窃取用户密钥或聊天记录**。
2. **引入热更新后的威胁变化**：
   - JS 热更新代码运行在 App 进程内部，**位于端到端解密之后、Keychain / `SecureStore` 访问边界之内**。
   - 如果热更新**没有强制端到端离线代码签名**，任何能篡改热更新响应的一方（被入侵的更新服务器、被盗的 Expo 账号、被劫持的 CDN 或恶意内部人）都可以向目标用户或全体用户推送恶意 JS，直接读取明文对话、窃取配对私钥或静默批准电脑端高危操作——**整个 E2EE 承诺会实质失效**。
3. **如果未来接入，必须满足的隔离架构**：
   - **强制端到端签名**：原生包内嵌签名公钥证书，不签名的包一概拒收；
   - **私钥完全离线 / 与在线服务隔离**：代码签名私钥只存于发布者离线环境或受保护的发布签名流程，**绝对不能部署到中继服务器或更新分发服务器上**；
   - **更新通道与中继通道彻底解耦**：热更新只走独立静态资源域名（如 `updates.<域名>`，静态对象存储 + CDN），不复用 `mobile-relay` 的进程、数据库、访问码或 TLS/身份密钥；自托管中继用户不因换中继地址而改变更新来源；
   - **最小化元数据**：更新请求不携带设备 ID、配对公钥、中继房间号或电脑名，仅携带 `runtimeVersion`、平台与当前更新 ID；
   - **审批安全底线不变**：即便支持热更新，面容/指纹校验、审批「看全再批」等高敏感边界改动仍应优先随原生版本审核发布并经独立安全复审，不走紧急热更通道「悄悄改规则」。

### 4. 成本测算（2026-12-15 查询）

#### 路线 A：Expo Update（官方托管）

按 `https://expo.dev/pricing`（2026-12-15 实查）：

| 档位 | 月费 | 包含更新 MAU | 包含流量 / 存储 | 端到端代码签名 | 超量单价 |
|---|---|---|---|---|---|
| Free | $0 | 1,000（硬上限，超限停更） | 100 GiB / 20 GiB | **不支持** | 无（硬截断） |
| Starter | $19/月 | 3,000 | 100 GiB / 20 GiB | **不支持** | $0.005/MAU；流量 $0.10/GiB；存储 $0.05/GiB |
| Production | $199/月 | 50,000 | 1 TiB / 1 TiB | **支持** | $0.005/MAU（50K–200K）；流量 $0.10/GiB |
| Enterprise | 定制 | 定制（1M+） | 40 TiB / 10 TiB | **支持** | 阶梯协议价 |

- 注：MAU 按「当月实际下载过至少一次热更新的独立设备」计费，同一设备当月下多次只算 1 个 MAU；未触发下载不计费。
- **核心账本**：浮屿因为安全模型要求**必须开端到端签名**，走官方托管起步价直接是 **$199/月（约 ¥1,440/月，约 ¥17,300/年）**，远高于个人开发者的苹果年费（¥688/年）与中继服务器成本，现阶段完全不划算。

#### 路线 B：自托管（`expo-updates` 客户端 + Expo Updates v1）

- **开源生态（2026-12-15 GitHub 实查）**：
  - `expo/custom-expo-updates-server`（540 stars，MIT，最后推送 2025-11-05）：Expo 官方的协议参考示例，适合照着实现极简静态/边缘服务端；
  - `mercuretechnologies/xprem`（原 `expo-open-ota`，755 stars，最后推送 2026-12-09，开源许可字段 `NOASSERTION` 需用前核对具体条款）：基于官方 Expo Updates 协议的自托管方案，带灰度、回滚与监控面板，支持自带对象存储和 CDN；
  - `gronxb/hot-updater`（1,880 stars，最后推送 2026-12-15，许可字段 `NOASSERTION` 需核对）：支持 Cloudflare / S3 / Supabase 与 `bsdiff` 差分，但**不走 `expo-updates` 协议**，需替换客户端原生底座，长期跟 Expo SDK 大版本升级存在维护风险。
- **直接费用**：
  - 若采用「本地/CI 离线生成并签名 `manifest.json` + bundle 上传至已有对象存储/CDN（如 R2 / EdgeOne / COS），配一个极简边缘函数按 `runtimeVersion` 与 `platform` 返回预签名 `multipart/mixed` 清单与 `expo-signature` 头」：
  - 假设单次 JS+资源包约 3–5 MB、5,000 活跃设备每月推 2 次热更 ≈ 30–50 GB 流量；在 R2（零出口流量费）或国内个人版 EdgeOne（参见 [mobile-app-accounts-and-costs.md](mobile-app-accounts-and-costs.md)，29.9 元/月量级）下，月成本仅在 **¥0–¥50 量级**，且不按 MAU 阶梯涨价。
- **隐性工程成本**：需要一次性开发与测试自托管发布/签名/回滚脚本（约 2–4 天工程量），并在每次证书临近到期前维护密钥轮换与演练；Expo 官方文档明确声明不对自定义更新服务端提供技术支持。

### 5. 落地建议（分阶段）

1. **现在（首版上线与第二阶段）：不接代码，保持现状。**
   - iOS 走 TestFlight + App Store 审核；Android 侧载包继续走 `androidUpdate.ts`（GitHub Releases 检查），未来 Play 渠道走 Play 更新。
   - 不提前把 `expo-updates` 装进 `src/mobile/package.json`，避免额外原生构建复杂度、隐私清单变动与首版审核不确定性。
2. **中期（用户稳定、原生底座冻结、确认存在紧急 JS 热修刚需时）：再单独开任务接入「自托管 Expo Updates v1 + 离线代码签名」。**
   - 原生侧：在一次常规版本升级中装入 `expo-updates`、配置 `runtimeVersion` 与内嵌代码签名证书，并设静默后台下载、下次冷启动生效（**不做首启强弹窗阻塞**）；
   - 服务端：极简无状态边缘路由 + 静态对象存储，**与 `mobile-relay` 完全分离**；发布脚本在离线/受保护构建环境完成签名后再上传产物与签名值；
   - 运维与演练：上线前在模拟器与真机实测三件事——① 正常热更、② 篡改清单字节被验签拒绝、③ 下发签名 `rollBackToEmbedded` 成功退回内置包；
   - 合规：热更发布清单加人工审查门禁（仅限缺陷修复、文案与协议兼容微调），同步更新 `docs/privacy.md` 与官网隐私页，说明检查更新时会请求的域名及所传字段（仅版本号与平台，不含个人与配对数据）。

## 来源

1. Apple App Review Guidelines（2.5.2、4.7 及 4.7.1–4.7.5，2026-12-15 实查）：https://developer.apple.com/app-store/review/guidelines/
2. Apple Developer Program License Agreement（原 3.3.2 / 现 3.3.1(B) Executable Code，2026-12-15 实查）：https://developer.apple.com/support/terms/apple-developer-program-license-agreement/
3. Google Play Policy — Device and Network Abuse（2026-12-15 实查）：https://support.google.com/googleplay/android-developer/answer/16559646
4. Expo Services Pricing（Free / Starter / Production / Enterprise 与 Over-the-air updates 价格及功能矩阵，2026-12-15 实查）：https://expo.dev/pricing
5. Expo Documentation — End-to-end code signing with Expo Update（2026-12-15 实查，页面更新日 2026-11-02）：https://docs.expo.dev/eas-update/code-signing/
6. Expo Documentation — Rollbacks（2026-12-15 实查）：https://docs.expo.dev/eas-update/rollbacks/
7. Expo Documentation — Error recovery（2026-12-15 实查，页面更新日 2026-11-30）：https://docs.expo.dev/eas-update/error-recovery/
8. Expo Documentation — Expo Updates v1 Technical Specification（`expo-expect-signature`、`expo-signature`、`rollBackToEmbedded`，2026-12-15 实查）：https://docs.expo.dev/technical-specs/expo-updates-1/
9. Expo Documentation — `expo-updates` SDK Reference（SDK 58 推荐版本与自定义服务端配置，2026-12-15 实查）：https://docs.expo.dev/versions/latest/sdk/updates/
10. Expo Custom Updates Server Reference（GitHub，2026-12-15 查得 540 stars / MIT）：https://github.com/expo/custom-expo-updates-server
11. `xprem`（原 `expo-open-ota`，GitHub，2026-12-15 查得 755 stars）：https://github.com/mercuretechnologies/xprem
12. `hot-updater`（GitHub，2026-12-15 查得 1,880 stars）：https://github.com/gronxb/hot-updater
