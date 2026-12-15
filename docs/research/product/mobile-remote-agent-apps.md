# 手机远控 AI 编程代理的同类 App

> 日期：2026-12-15。问题：同类 App 都有什么功能，哪些值得浮屿手机 App 加上。范围：用 Gemini 的联网调研代理查官方远控（Claude Code Remote Control、ChatGPT 里的 Codex、Cursor、GitHub Mobile、Jules）、独立与开源 App（Happy、Omnara、VibeTunnel、Kibbler、CodeRemote、Sled、Conductor、Terragon 等）、SSH 类方案和国内产品，以及商店评价、Reddit、Hacker News、GitHub issue。相关任务：E113.19（第二阶段 #2117）、E113.19.29–E113.19.33

## 结论

调研报告是模型联网汇总的，**下面的事实统筹没有逐条点开来源核对，一律当「未核实」看**；据此建的任务只取方向，动手前各任务自己再核实一次。报告全文在本机 `~/.fuyu-dispatch/agy-mobile/research-2026-12-15.md`，不进仓库。

同类产品的共同点是：能从手机新建会话、回复、审批、看改动。浮屿已有的配对、会话、回复、停止、审批、待办、剪贴板、文件、电脑页、桌面视图、语音、加密推送在这一类里算齐全；第二阶段 10 项里的新建会话、回答提问、发图片、分类推送、流式输出正是别家已有而我们缺的。

报告之外值得加的，按用处排：

| 做什么 | 为什么 | 任务 |
|---|---|---|
| 锁屏和灵动岛上的实时进度（iOS Live Activity），安卓常驻通知显示进度 | 用户最常夸的一类功能：不打开 App 就知道跑到哪了、要不要自己出手 | E113.19.29 |
| 手机上看用量和额度，快用完、已用完时提醒 | 抱怨最多的一条：手机上等了半小时，回电脑才发现额度早用完了 | E113.19.30 |
| 输入栏快捷回复和斜杠命令 | 手机打字慢；「继续」「重试」和各代理的斜杠命令一点就发 | E113.19.31 |
| 看这一轮改了哪些文件和改动内容（只读），以及仓库状态 | 离开电脑时要判断该不该批准、做得对不对，只看对话不够 | E113.19.32 |
| 代理运行时不让电脑睡眠；电脑睡了能从手机叫醒（同一局域网） | 「出门后电脑睡了就失联」是这类 App 的通病 | E113.19.33 |

新建会话时可选「在单独的 git worktree 里做」，并进 E113.19.20 的设计。

不做或以后再说：手表和主屏小组件（等 Live Activity 做完再评估）、会话历史语义搜索（先看电脑端有没有全文搜索可透传）、云端接力、多代理拓扑视图、跨项目记忆库、拍照转结构化输入、按时间滑动授权。这些要么投入大、要么和「电脑在本机、内容不上云」的做法不合。

报告列的别家通病，我们要自查：输入框字号小于 16 导致放大、键盘挡住批准按钮、按钮小于 44 pt、Wi-Fi 切蜂窝后连接静默挂死。前三条 E113.19.10 / .11 已处理，换网络在 E113.19.13 真机验收里测。

上架风险：远程执行类 App 容易被按审核指南 2.5.2 问「是否下载并执行代码」，说明里要写清代码只在用户自己的电脑上跑、手机只是遥控；有收费就要按 3.1.1 走内购（我们首版不收费）。

## 详细

报告里的功能对比（未核实）：

为清晰呈现当前市场的技术能力断层与同质化竞争点，下表对关键移动端伴侣应用的核心能力进行了结构化比对（基于2026年12月数据，部分开源产品能力取决于开发者的部署策略）。该矩阵涵盖了从连接机制、鉴权策略到高阶任务规划与UI呈现的各个维度。

| 核心特性与能力维度 | Anthropic Claude | OpenAI Codex | Cursor Mobile | Happy Coder | Omnara | VibeTunnel | 传统终端 (mosh+tmux) | Trae (ByteDance) |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **基础平台支持** | iOS / Android | iOS / Android | iOS / Web | iOS/Android/Web | Web / Mobile | Web Browser | iOS (Blink/Termius) | iOS / Android |
| **底层连接架构** | Anthropic API | E2EE Relay中继 | Cloud API | E2EE中继 (可自建)| Postgres / Web | WS/HTTP 映射 | Tailscale/SSH/UDP | Cloud / 账号绑定 |
| **设备配对方式** | QR码扫描 | QR码扫描 | ❌ (强依赖账号登录) | QR码扫描 | QR码扫描 / 账号 | ❌ (命令行直连) | ❌ (密钥/密码) | ✅ (扫码/账号体系) |
| **移动端新建会话** | ✅ (2026年8月起) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ (纯命令输入) | ✅ |
| **环境与权限选择** | ✅ (选库/选模型) | ✅ | ✅ (选项目/模型) | ✅ | ✅ | ⚠️ (全凭命令行参数)| ⚠️ (全凭命令行参数)| ✅ (细粒度UI选择) |
| **工具调用审批流** | ✅ (原生卡片UI) | ✅ (交互式UI) | ✅ (PR审查为主) | ✅ (高优推送) | ✅ (语音/文本) | ✅ (纯命令行交互)| ✅ (纯命令行交互)| ✅ (UI级审批) |
| **流式日志与进度** | ✅ | ✅ | ✅ | ✅ (毫秒级同步) | ✅ | ✅ (真实Xterm.js)| ✅ (真实原生终端)| ✅ (智能折叠摘要) |
| **Diff视图与合并** | ✅ (内置可视化) | ✅ | ✅ (极度强化PR流)| ✅ | ✅ (块状视图) | ✅ (依赖CLI如Git) | ✅ (依赖CLI如Git) | ✅ (UI级代码对比) |
| **多模态输入交互** | ✅ (相册/相机) | ✅ (支持图像) | ✅ (语音输入) | ✅ (语音/剪贴板) | ✅ (深度语音优先) | ❌ | ❌ | ✅ (跨设备发图/语音)|
| **外围系统感知通知**| ✅ (普通推送) | ✅ | ✅ (Live Activities)| ✅ (自定义粒度推送)| ✅ | ❌ | ⚠️ (仅Moshi支持) | ✅ (高优锁屏警报) |
| **离线缓存与队列** | ❌ | ❌ | ✅ (云端异步驻留) | ✅ (Pub/Sub消息队) | ⚠️ | ❌ | ❌ (依赖tmux驻留)| ✅ (跨项目记忆库) |
| **多设备并发管理** | ❌ (偏单实例) | ❌ | ✅ (Cloud Agents) | ✅ (沙箱独立工作树)| ✅ (分离式Worker) | ✅ | ✅ | ✅ |
| **计划与定时任务** | ❌ | ❌ | ✅ | ✅ | ⚠️ | ❌ | ❌ | ✅ |
| **使用量与额度展示**| ❌ (痛点) | ⚠️ | ✅ (详细额度) | ✅ (API消耗统计) | ✅ | ❌ | ❌ | ✅ (精细Token统计)|
| **纯原生终端透传** | ❌ | ❌ | ❌ | ❌ (抽象为对话UI) | ❌ | ✅ (底层双向映射) | ✅ (全功能终端) | ❌ |
| **跨设备团队共享** | ⚠️ (限Enterprise) | ❌ | ⚠️ (分享链接) | ✅ (自建团队服务器)| ✅ | ❌ | ✅ (Termius密钥库) | ✅ (企业级协作) |
| **会话检索与历史** | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ (需配置日志) | ✅ |
| **Slash快捷指令** | ❌ | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |
| **WoL唤醒与防休眠**| ❌ | ❌ | ❌ | ⚠️ (自研脚本配合) | ❌ | ❌ | ❌ | ❌ |
| **安全机制执行域** | 本地MCP/容器 | 本地执行/Codex云| 云端沙箱 (隔离) | 本地物理硬件环境 | 解耦(Worker执行) | 本地终端环境暴露| 本地或私有云服务器| 云端沙箱/绑定端侧 |
| **核心商业定价** | 包含于Pro生态 | 包含于Plus生态 | 30美元/月起步 | 免费开源 (带API) | 开源BYOC/托管收费| 免费开源MIT | App买断制或订阅制| 基础免费/Pro版订阅|

*矩阵阅读指南：✅ = 官方原生深度支持并针对移动端UI优化；❌ = 不支持、设计缺失或刻意剥离该能力；⚠️ = 存在折中方案、需重度依赖第三方工具组合或纯靠硬核命令行实现。*

## 来源

报告给的是搜索跳转链接，不稳定，这里只列来源站点（未逐条核实），原链接在本机报告全文里：genai.works、csdn.net、steipete.me、withwillow.ai、flowtools.co、cursor.com、devdocs.ai、builtbyfoundry.io、google.com、quicktui.ai、kaino.dev、andreagrandi.it、vc.ru、aat.ee、apple.com、envhaven.com、medium.com、kevinwelter.com、hermes-ai.net、claudecodenotifier.com、claude.com、timmcallister.io、reddit.com、ofox.ai、wikipedia.org、techsauce.co、codeagentswarm.com、codeagent-mobile.com、dchaley.com、nimbalyst.com、techradar.com、indiatimes.com、mindstudio.ai、webdeveloper.com、cosyra.com、note.com、buildingagenticai.com、github.com、ecanarys.com、omidsaffari.com、better-design.com、buildfastwithai.com、aiagentslist.io、totalum.app、warp.dev、ctrlops.io、codesail.app、wenhaofree.com、sourceforge.net、happy.engineering、denv.it、getbb.app、softrankings.com、uniocommunity.com、ai.engineer、omnara.com、voiceaispace.com、einverne.info、kibbler.dev、visualstudio.com、jetbrains.com、revuo.ai、producthunt.com、toolvind.com、onei.ai、codewithme.ai、moge.ai、embeddings.au、youtube.com、explainx.ai、pilotdev.fr、kareemf.com、redock.dev、getmoshi.app、trae.ai、stack18.com、secondtalent.com、zakariaelahbabi.com、agenticindex.io、pandaily.com、softonic.com、aliyun.com、tencent.com、tencentcloud.com、duososo.com、francisokafor.com、kimi.ai、zol.com.cn、itiger.com、cnblogs.com、thetoolnerd.com、adobe.com、humansfix.ai、emergent.sh、shipnative.dev、molodetz.nl、dev.to、digia.tech、manuals.plus、axonbuild.com、promptquorum.com、gizmodo.com、diffchecker.com、appsubmitter.io、funnelfox.com、revenuecat.com、epicora.com.br。
