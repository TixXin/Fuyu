# Fuyu Next 未推改动只读审查（2026-12-30）

范围是 `origin/main` 之后、当时还没推的新版改动，分四路读代码。**全部只是静态阅读，没复现、没跑测试，一处代码都没改。**改动量大，没有逐行读完，这份清单之外不代表没问题。

路径相对 `src/fuyu/`。把握分“确认”（代码路径已核到）和“疑似”（要靠时序或没追到底）。

## 先看这几条

| # | 问题 | 把握 | 位置 |
|---|---|---|---|
| 1 | 排查问题插件期间更新或回退过的插件，排查结束后一直停在暂停，还可能把排查结果引偏 | 确认 | `app/kernel/src/hunt/resume.rs:112-130`、`app/kernel/src/hunt.rs:156` |
| 2 | 笔记正文打字时插件重画（如往同一篇粘图），还没交上去的字被旧内容盖掉。官方插件现在停用，别的插件在 `on` 里带版本号同样中招 | 确认 | `app/render/src/kept/area.rs:128,148-151`、`plugins/notes/src/page.rs:151,160` |
| 3 | 插件详情页的启用开关和“重试”可点但不启停，只提示去列表里用卡片开关 | 确认 | `app/shell/settings/src/fresh/plugins/switch.rs:232,238`、`fresh/detail.rs:171,224` |
| 4 | 首页卡片改尺寸或换屏后拖文件上去没反应，离开首页再回来才恢复 | 确认 | `app/fuyu/src/plugins/home/drop_files.rs:481-515` |

## 插件内核

| 问题 | 把握 | 位置 |
|---|---|---|
| 插件发来的输入框编辑在锁忙时被当作过期丢掉，不重试不记日志 | 机制确认 | `app/kernel/src/news.rs:166-175` |
| 排查结束时恢复超时，插件留在暂停且不再自动重试 | 疑似 | `app/kernel/src/hunt/resume.rs:135-147` |
| 悬浮卡正文和普通按钮的点击在锁忙时消失 | 机制确认 | `app/kernel/src/unit/hover_press.rs:119-121`、`app/fuyu/src/plugins/hovers.rs:96,103` |
| 设置页动作实际执行了却报失败，重试可能执行两次 | 疑似 | `app/kernel/src/kernel/settings_action.rs:19` |
| 插件停下前刚发的编辑丢失，窗口很窄 | 疑似 | `app/kernel/src/unit/heard.rs:222`、`app/kernel/src/news.rs:185` |

## 设置窗口

路径相对 `app/shell/settings/src/`。

| 问题 | 把握 | 位置 |
|---|---|---|
| 连续卸载两个插件，前一个的失败不提示 | 确认 | `fresh/plugin_about/uninstall.rs:123` |
| 安装或更新返回前离开页面或又装了别的，失败不提示 | 确认 | `fresh/market/offer.rs:164` |
| 改代理地址和密码时保存失败，新密码可能留给旧地址 | 疑似 | `fresh/kept.rs:385-399` |
| “全部还原”时离开面板，外观几行不还原也不提示 | 疑似 | `fresh/panels/look_restore.rs:168,195-237` |

## 岛、组件库和渲染

| 问题 | 把握 | 位置 |
|---|---|---|
| 停顿提交的正文框被重画成禁用或换发送方式时，没交的尾巴不再补交 | 疑似 | `app/render/src/kept/area.rs:129,148-154` |
| 收起条右键菜单开着时来提醒，之后选任何项都没反应 | 确认 | `app/shell/ui/src/island/resize/bar.rs:42-52,255` |
| 按钮快捷键与生效的键绑定撞键时两边都不执行 | 疑似 | `app/kit/src/shortcut.rs:609` |
| 弹层或抽屉里有待确认的红按钮且焦点在输入框时，Esc 没反应 | 疑似 | `app/kit/src/popover/mod.rs:306`、`app/kit/src/drawer.rs:186` |

## 主程序和市场

| 问题 | 把握 | 位置 |
|---|---|---|
| Cmd+Q、注销或关机时收尾可能没做完就结束进程，下次被当成异常退出。救援模式和启动阶段没有兜底 | 疑似，主要是 Mac | `app/fuyu/src/app/leaving.rs:234-268` |
| 加载失败显示“重试”的桌面卡拖不动也缩放不了，可能是有意的 | 行为确认 | `app/fuyu/src/plugins/desktop/drag/tree.rs:915` |

## 没看到的部分

- `sdk/` 整批基本没审，Rust 与 Node 一致性和旧数据兼容没有结论。
- 各路的测试文件基本没读。
- 设置窗口约 2.9 万行只看了高风险路径；首页、通知页、外观重置、插件列表视图大多没看。
- 岛的侧翼、预览层、分页大部分，组件库里偏视觉的部分，macOS 专属分支。
