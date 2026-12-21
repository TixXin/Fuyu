# 贡献者页

设置 → 关于 → 贡献者 展示帮助浮屿成长的每一位伙伴：写代码的人、在 GitHub 提议题的人，以及在微信群里反馈的人。页面代码在 `src/desktop/ui/features/updater/contributors/`，挂在内置插件 `updater` 的设置分区 `about.contributors`（分类 `aboutContributors`）下，经典、三栏、七入口三种设置布局都能进入，设置搜索支持搜「贡献者 / 致谢 / 鸣谢 / contributors / credits」。

## 四种视图与切换

页面右上角提供 4 种视图分段切换（窄窗口自动收为图标并保留提示），焦点位于页面内时也可用键盘左右方向键循环切换，当前选择保存在 `localStorage` 的 `fuyu-about-contributors-view`：

1. **浮屿群岛**：全部代码贡献者、议题反馈者与群友都作为漂浮小岛出现在海面上，起源 `flyl1u` 与主创 `TixXin` 居中相连，其余成员按贡献分档通过确定性防重叠布局铺开；悬停、聚焦或点击小岛可在下方详情卡查看角色、统计与 GitHub 链接（群友无链接）。
2. **片尾字幕**：按角色分段（含独立「微信群伙伴」分组）匀速向上滚动，支持悬停/滚轮暂停、暂停/继续、倍速（`1×` / `1.7×`）、重播与跳至尾声。
3. **潮汐时间线**：从 `2026-07-04` 第一行代码沿潮汐中轴展示项目里程碑与首次参与的贡献者、反馈者与群友。
4. **致谢卡片墙**：顶部统计数字条 + 线性图标贡献类型筛选 + 分级便当格卡片，含独立「微信群伙伴」分组。

开启系统「减少动画」或省电模式时，自动停掉群岛漂浮动画与片尾自动滚动，切换为静态排版。

## 离线数据与头像更新

贡献者数据与小头像随版本静态打包，应用运行时**不发任何网络请求**：

- 数据文件：`src/desktop/ui/features/updater/contributors/data/contributors.json`
- 打包头像：`src/desktop/ui/features/updater/contributors/data/avatars/`（GitHub 头像为 `gh-<login>.png`，群友头像为 `wx-<id>.jpg`；页面通过 `import.meta.glob` 解析，缺失或加载失败时显示按名字确定性着色的首字母圆）
- 人工备注：`scripts/build/contributors-notes.json`（维护角色、中英文贡献说明、里程碑、社区致谢与机器人信息；无人工说明的成员不显示描述行）

需要刷新数据时，在仓库根目录运行：

```bash
pnpm contributors:update
```

脚本 `scripts/build/contributors.mjs` 会依次执行：

1. 经 `gh api` 拉取 `TixXin/fuyu` 的代码贡献者（排除机器人）与首次提交日期，以及仓库星标、分叉与官方插件数量。
2. 经 `gh api` 拉取全部议题作者（排除 PR、机器人与维护者自身），统计议题数与首次议题日期。
3. 调用 `fuxi-fb contributors --json --avatars-dir <临时目录>` 导入微信群反馈伙伴与头像；命令不存在、执行失败或输出异常时保留上次的 `groupMembers` 与已有头像并打印警告，不会中断脚本。
4. 下载 GitHub 96px 头像并合并 `scripts/build/contributors-notes.json`，写出不含邮箱与微信号的 `contributors.json`。
