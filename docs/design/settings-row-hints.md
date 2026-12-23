# 设置行说明与信息图标气泡规范

全局方向见 [README.md](README.md)，设置窗口布局见 [settings.md](settings.md)，动效档位见 [motion.md](motion.md)。

本规范适用于设置窗口中所有基于 `SettingsRow`（含 `SettingsToggleRow`、`SettingsSliderRow`、`SettingsNumberRow`、`SettingsFolderRow`、`SettingsSecretRow`）的设置项，涵盖内置基础页、各功能设置页以及官方与第三方插件的设置页。

---

## 核心原则

1. **默认单行「标题 + 控件」**：设置页的首要任务是快速扫读定位并调整选项。每行下面挂大段灰字会撑高行距、稀释视觉焦点，把设置窗口变成说明书。
2. **先改标题，再挂图标，绝不复读**：如果把标题写准确就能看懂，连 `ⓘ` 信息图标也不要挂——到处排满图标同样会造成视觉噪音。
3. **静态解释收进 `ⓘ`，动态状态留在行内**：静态解释按需查阅，报错、缺失权限、不可逆后果等即时反馈必须一眼可见，绝不藏进悬停气泡。
4. **视觉做减法，搜索不降级**：收进 `ⓘ` 的说明文案仍参与设置搜索（通过 `data-search-hint` 写入索引），避免界面清爽后搜不到关键词。

---

## 四级信息分流

新增或修改设置项时，按信息性质严格归入以下四档：

| 级别 | 信息性质 | 呈现方式 | 组件属性 / 写法 | 典型例子 |
|---|---|---|---|---|
| **1. 删** | 与标题同义的复读解释、显而易见的用法 | **不显示说明，也不加 `ⓘ`**；标题不清就先改标题 | 不传 `hint`，不传 `description` | 「鼠标移开后自动收起」下写「移出后自动收起」；「震动强度」下写「切换档位时轻震一次」 |
| **2. 藏（`ⓘ` 气泡）** | 静态补充说明、生效前提、边界条件、默认值或原理说明 | **标题右侧 `ⓘ` 信息图标**，悬停 / 聚焦 / 点击展开多行气泡 | `hint={...}` | 「露出宽度」关于浏览器标签页点击穿透的说明；「悬停芯片显示详情」的工作方式；「多卡自动轮播」的暂停规则 |
| **3. 留（行内小字）** | **动态状态**、**报错信息**、**缺失权限 / 依赖**、**关闭或操作的即时后果 / 风险提示**、**当前生效值或只读摘要** | 保留在标题下方的行内副文本（`.settings-row__description`） | `description={...}` | 开发版禁用开机自启的原因；保存失败报错；关闭托盘图标后的找回方式；本机权限状态；当前已选账号 / 运行状态 |
| **4. 归组（组标题 `ⓘ` 或短脚注）** | 同一分组多行共用的背景、限制或不开放范围 | 静态背景放组标题旁的 `ⓘ`；必须一眼看到的一句话（≤ 100 字符）放卡片下方的 `SettingsFootnote` | `<SettingsGroup hint={...}>` / `<SettingsGroup footer={<SettingsFootnote text={...} />}>` | 本机接口不开放的能力范围；更新的上次/下次检查时间说明 |

### 判定口诀

问自己三个问题：
1. **去掉这句话，用户看标题和右侧控件能不能懂？** → 能懂就**直接删**。
2. **不展开这句话，用户会不会不知道当前出了错、缺了权限、或者点完踩坑？** → 会就**留行内 `description`**。
3. **其余静态解释** → 放 **`hint`**（单行行级）或 **`SettingsFootnote`**（整组共用）。

---

## `ⓘ` 信息图标与多行气泡规格

### 触发图标（`.settings-row__info`）

- **位置**：紧贴标题右侧，位于 `.settings-row__heading` 内（若同时存在 `NEW` 徽章，顺序为「标题 → `ⓘ` → `NEW`」）。
- **形态**：lucide-react `Info` 图标，`13px`，`strokeWidth={2}`；按钮可点击热区 `20 × 20px`（不撑高标题行），圆角 `var(--radius-circle)`。
- **颜色**：默认 `var(--color-text-subtle)`，悬停 / 聚焦 / 展开态提亮为 `var(--color-text)` 并铺一层 `var(--color-white-a08)` 淡底；不使用强调色常亮，避免满屏亮点。
- **点击隔离**：图标按钮独立于标题 `<label htmlFor={labelFor}>` 之外，点击 `ⓘ` 只切换说明气泡，**不得**误触右侧开关或聚焦输入框。
- **无障碍**：必须为原生 `<button type="button">`，携带本地化 `aria-label`（如「查看说明」/ `"More info"`）、`aria-expanded` 与 `aria-describedby`（展开时指向气泡 `id`），支持键盘 `Tab` 聚焦与 `:focus-visible` 焦点环。

### 多行气泡（`.settings-info-hint__popover`）

设置行的说明通常是完整短句，**不得复用单行截断的 `IconButtonTooltip`（`white-space: nowrap`）**，应使用 `SettingsRow` 内置的 `SettingsInfoHint`：

- **排版**：`max-width: 300px`（窄屏自动钳制在 `calc(100vw - 24px)` 内）、`padding: 8px 11px`、`font-size: 12px`、`line-height: 1.5`、`white-space: normal`、`word-break: break-word`；文字色 `var(--color-text-strong)`。
- **表面**：Portal 挂载到最近的 `.settings-stage` / `.island-light`（回退 `document.body`），`position: fixed`，`z-index: 80`；深色底 `var(--settings-card, #1b1d22)` 配高对比边框 `rgba(var(--overlay-rgb, 255, 255, 255), 0.14)` 与柔和投影，浅色模式 `.island-light` 下使用 `var(--popover-fill, #ffffff)` 配 `rgba(var(--overlay-rgb, 24, 24, 30), 0.12)` 边框。
- **定位**：优先显示在 `ⓘ` 上方（间距 `8px`），顶部空间不足时自动翻转至下方；水平居中于图标并按视口左右留 `12px` 安全边距钳制；滚动容器滚动时自动收起。
- **触发与关闭**：
  - **鼠标悬停**：延迟 `160ms` 展开（符合 `--motion-base` 节奏，避免划过误触同时比普通 400ms 工具提示更跟手）；移出后留 `120ms` 宽限期，指针移入气泡本体时保持常显（支持选中复制文字）。
  - **键盘聚焦**：`:focus-visible` 立即展开，`blur` 关闭。
  - **点击固定**：点击 `ⓘ` 在打开/关闭间切换并固定显示，再次点击图标、点击页面其他区域或按 `Escape` 关闭。
- **动效（遵守 [motion.md](motion.md)）**：气泡带文字，**只做纯透明度淡入**（`opacity: 0 → 1`，`var(--motion-base)` `var(--motion-ease-out)` `backwards`），**禁止**位移或缩放动画；同文件写 `@media (prefers-reduced-motion: reduce)` 禁用动画。

---

## 组件 API 与搜索索引约定

### 通用设置行组件

以下组件统一提供 `hint?: ReactNode` 与 `description?: ReactNode`：

- `SettingsRow`
- `SettingsToggleRow`
- `SettingsSliderRow`
- `SettingsNumberRow`
- `SettingsFolderRow`
- `SettingsSecretRow`

语义分工：
- `hint`：静态解释文本 → 渲染为标题旁 `ⓘ` 信息气泡，并将纯文本写入行容器的 `data-search-hint` 属性（供搜索索引采集）。
- `description`：仅用于行内动态状态、报错、权限或高风险后果提示 → 渲染为标题下 `.settings-row__description`。

### 搜索索引

- `tests/regression/settings/settings-search-index.tsx` 与 `pnpm settings:index` 在采集每行可搜索文本时，同时读取 `.settings-row__description` 与 `row.dataset.searchHint`（拼接或回退写入条目的 `description` 检索字段）。
- 修改、增删设置行的 `hint` 或 `description` 后，按 `src/desktop/ui/AGENTS.md` 要求运行 `pnpm settings:index` 同步更新 `src/desktop/ui/windows/settings/searchIndex.json`。

---

## 自动检查

`tests/regression/settings/settings-search-index.tsx` 逐页打开设置窗口，以下情况直接判失败：

- 页面上能看到类名以 `__hint` 或 `__intro` 结尾、且有文字的元素。这两个后缀只留给静态说明用，静态说明应该收进 `ⓘ`。动态状态、警告、空状态改用 `__status`、`__warning`、`__empty` 这类说清用途的类名。
- `SettingsFootnote` 超过 100 个字符。长的背景说明放进组标题旁的 `ⓘ`（`<SettingsGroup hint={...}>`），脚注只留一句必须一眼看到的话（隐私承诺、数据丢失、安全风险）。

组标题挂 `ⓘ` 用 `SettingsGroup` 的 `hint` 属性；没有组标题、也不是设置行的地方，在最近的标题后面放 `SettingsInfoHint`。

## 代码评审自查清单

- [ ] 新设置的标题是否已足够清晰？能删说明就删，不堆砌 `ⓘ`。
- [ ] 所有静态补充说明是否传入 `hint` 而非 `description`？
- [ ] 动态报错、权限缺失、关闭后果、当前值摘要是否留在行内 `description`，未被藏进 `ⓘ`？
- [ ] 点击 `ⓘ` 不会意外切换开关或触发标题 `<label>`？
- [ ] 气泡在深色、浅色主题和窄窗口边界下均无截断、无对比度问题？
- [ ] 运行 `pnpm settings:index` 后，原来靠说明文字搜得到的设置项仍然可搜？
