# 关于页里的贡献页

> 日期：2026-12-21。问题：设置「关于」里加一个贡献者页面，要新颖、好看、优雅，先出预览页、至少 3 种方案。范围：WebSearch 搜开源项目贡献者 / 鸣谢页（Open Library、Eleventy、Blender、Obsidian、ServerOS、TurboWarp 等）、All Contributors 贡献类型、头像墙工具（contrib.rocks 及替代品）、片尾字幕与星图类网页、GitHub Skyline；`gh api` 取本仓库贡献者、issue 作者。预览页：[about-contributors-preview.html](../../investigations/previews/about-contributors-preview.html)。

## 结论

- **常见做法只有两类**：一是自动生成的头像墙（contrib.rocks、Vue 的贡献者组件），省事但千篇一律、只算代码提交；二是按角色手写的鸣谢名单（Blender、Obsidian、Kustom、Capivara：开发 / 翻译 / 测试 / 插件作者分组），有人情味但要人维护。做得好的页面把两者合起来：自动数据保证不过时，手写的一段话和分组让它像「感谢」而不是「统计」。
- **只算提交会漏掉大多数人**：All Contributors 定了 30 多种贡献类型（代码、文档、设计、翻译、测试、反馈、插件、平台移植、无障碍等），专门为了把非代码贡献也算进去。浮屿这边提 issue 的有 20 多人、群反馈更多，名单里应当有他们。
- **新颖的方向**来自网页设计而不是软件鸣谢页：片尾字幕滚动（CSS 动画 / 3D 透视）、星图连线、按时间线讲项目故事（Blindsight 片方网站在每段结尾写参与人数与工时）、GitHub Skyline 把贡献变成立体城市。这些在桌面软件的关于页里几乎没人用，正好拿来做差异化。
- **建议**：预览里给 4 个方案，前 3 个大胆、第 4 个稳妥：
  1. **浮屿群岛**：每位贡献者是一座漂浮的小岛 / 水母，大小按贡献量，轻轻浮动，悬停出卡片。最贴品牌（水母、浮屿）。
  2. **片尾字幕**：像电影结尾一样按角色缓缓滚动，悬停暂停，最后一屏写「以及群里每一位提过反馈的你」和参与入口。
  3. **潮汐时间线**：从 2026-07-04 第一行代码开始，沿时间轴讲项目故事，每位贡献者出现在他第一次贡献的那一刻，穿插改名、插件第 3 版、600 星等里程碑。
  4. **致谢卡片墙**：按贡献类型分组的便当格卡片 + 顶部数字条，信息密度高、最容易落地，可以做其他三种的「列表视图」兜底。
- 落地时数据建议**构建期从 GitHub 拉一次写成 JSON 随版本发**（关于页离线也能看，不在运行时打 GitHub API），非代码贡献（反馈、测试、翻译）手工维护一份名单合并进去。上游 fly-island 的作者 flyl1u 应当单独放在「起源」位置。

## 详细

### 别人怎么做

| 项目 | 做法 | 可借鉴 |
|---|---|---|
| Open Library 团队页 | 不只列员工，按负责人、研究员、志愿者等多个方向展示 | 按角色分层 |
| ServerOS 贡献者页 | 顶部是人数、提交数、仓库数的实时总数，再加参与入口 | 数字条 + 行动按钮 |
| Eleventy 鸣谢页 | 代码贡献者链到 GitHub，资助者单独一组 | 不同贡献分组 |
| Blender 鸣谢页 | 每个大版本用脚本从提交历史生成；曾因脚本漏扫附加组件仓库漏掉作者，社区也讨论过给非提交者署名 | 自动生成会漏人，要有手工补充 |
| Obsidian 鸣谢页 | 单列「功能借鉴自哪些插件作者」，还有第三方库和译者 | 给上游 / 插件作者单独位置 |
| Kustom、Capivara | 每人一行写清贡献类型（翻译、测试、修 bug） | 名字旁写做了什么 |
| itch 桌面端 | 在应用内更新日志里点名致谢 | 和「更新了什么」联动 |

### 贡献类型

All Contributors 的类型表（代码、文档、设计、翻译、测试、问题反馈、插件、平台移植、无障碍、用户测试、维护、指导等）每种对应一个 emoji，也允许项目自定义。浮屿可以用 lucide 图标代替 emoji，取其中与本项目相关的 8 类：代码、设计、文档、插件、平台移植（macOS / 手机）、测试、反馈、翻译。

### 头像墙工具

contrib.rocks 生成仓库前若干名贡献者的头像图，依赖 GitHub 公共 API，会受限流影响；替代品有 ghcontrib（过滤机器人、9×5 网格）、可自托管的 contributors、实时更新的 Contri.buzz。它们适合 README，不适合放进应用：只按提交数、不分角色、要联网。

### 新颖的视觉手法

- 片尾字幕：CSS 关键帧让名单向上滚动，或星战式 3D 透视滚动；上下边缘渐隐。
- 星图：绝对定位的点加渐变连线画星座，滚动驱动。
- 讲故事：Blindsight 片方网站把团队成员和每段工作的人数、工时串成可浏览的「记忆」。
- 立体化：GitHub Skyline 把一年的贡献格子变成 3D 城市，可以打印。

### 本仓库的数据（2026-12-21 查）

- 代码贡献者（`gh api repos/TixXin/fuyu/contributors`，去掉机器人）：TixXin 9017、ShengLin1001 237、flyl1u 142、yiumanlenong 17、abramovathekla621 5、feiyu-labs 5、Toastaspiring 3、Chenxuan-Xie 1。
- flyl1u 是上游 fly-island 的作者，仓库最早一次提交 2026-07-04 出自他；2026-11-10 改名浮屿。
- issue 作者 24 位，除维护者外较多的有 QinqianFR 11、leonsong09 4、pengtao0809-ui 3、lisiwen 3。
- 仓库 602 星、12 个分叉；官方插件 28 个。

## 来源

- [Open Library 新团队页](https://blog.openlibrary.org/2024/05/20/the-new-open-library-team-page/)
- [ServerOS 贡献者页（SaaSFrame）](https://www.saasframe.io/examples/serveros-contributors-page)
- [Eleventy 鸣谢页](https://v1.11ty.dev/docs/credits/)
- [freeCodeCamp：如何认可开源贡献者](https://www.freecodecamp.org/news/how-to-recognize-your-open-source-project-contributors-and-grow-your-community-3eaa472344ab/)
- [Blender 鸣谢页](https://www.blender.org/about/credits/)、[邮件列表：附加组件作者被漏掉](https://lists.blender.org/pipermail/bf-committers/2021-June/051055.html)、[给非提交者署名的讨论](https://projects.blender.org/blender/blender/issues/109438)
- [Obsidian 鸣谢页](https://obsidian.md/help/credits)
- [Capivara 贡献者](https://capivara.sourceforge.net/contributors.html)、[Kustom 鸣谢](https://docs.kustom.rocks/docs/general_information/credits/)、[itch 桌面端帮助](https://itch.io/docs/itch/developing/help.html)
- [All Contributors 贡献类型表](https://allcontributors.org/docs/en/emoji-key)、[概述](https://allcontributors.org/docs/en/overview)
- [ghcontrib](https://github.com/zly2006/ghcontrib)、[contributors（自托管）](https://github.com/Isaiah-Hamilton/contributors)、[Contri.buzz](https://www.trendhunter.com/trends/contribuzz)
- [CSS 片尾字幕（MediaWiki）](https://www.mediawiki.org/wiki/Snippets/Movie_Credits)、[星战开场滚动（DEV）](https://dev.to/christopherkade/developing-the-star-wars-opening-crawl-in-htmlcss-2j9e)、[星图滚动（Awwwards）](https://www.awwwards.com/inspiration/project-constellations-scroll-scrubbing-kim-seunghyuk)、[Blindsight（CommArts）](https://www.commarts.com/webpicks/blindsight)
- [GitHub Skyline CLI](https://github.com/github/gh-skyline)
