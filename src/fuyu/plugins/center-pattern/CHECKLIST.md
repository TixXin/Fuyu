# 中心图案和宠物：行为清单

出处 `docs/architecture/rust-rewrite/capture-ai-media.md`「十三、宠物」、`docs/architecture/rust-rewrite/shell.md`「收起条」中心对齐条目、`docs/architecture/rust-rewrite/data-and-contracts.md`「pets/」、以及方案 `docs/architecture/rust-rewrite/features/media-messages.md`「center-pattern」。

## 设置项

- [x] `pattern`：默认 `eyes`，支持 `eyes` / `bird` / `orb` / `cat` / `mark` / `pet`，未知值退回 `eyes`（有测试）
- [x] `pet`：默认 `xiaoba`，空字符串表示未选，显示眼睛（有测试）
- [x] `size`：默认 24，限制在 16–30 并取整；非有限数退回 24（有测试）
- [x] `jellyfishNightDoze`：默认关，开着时本地时间 23:00–06:00 打瞌睡（有测试）
- [x] 首次启动经 `legacy/v1` 从旧版 `plugins-v3/plugins.yml` 和 `fuyu-settings` 迁移配置（只读旧文件；读不全时不标记已迁移，下次再试）（有测试）

## 心情与行为

- [x] 无活动时为空闲动作（有测试）
- [x] 心情优先级：代理等你 100 > 在跑 90 > 压缩 85 > 失败 82 > 可能停了 78 > 刚完成 75（保持 3 秒）> 计时 60 > 音乐 45 > 插件（最高 40，默认 30）> 夜间打瞌睡 10 > 空闲 0（有测试）
- [x] 同优先级按 `updatedAt` 更新时间新的优先；过期信号（`expiresAt <= now`）和 `idle` 信号忽略（有测试）
- [x] 宠物 5 个动作映射：空闲、忙、等待、失败、完成（压缩 / 音乐 / 计时算忙；可能停了算失败；打瞌睡算空闲）（有测试）
- [x] 刚完成状态保持 3 秒后自动通过 `timer/v1` 到点回落；夜间打瞌睡在 06:00 / 23:00 及换时区时自动刷新（有测试）
- [ ] `agents/v1` 的 `Session` 订阅驱动等待 / 运行 / 失败 / 可能停了 / 刚完成状态（已接入并有测试；但 `agents/v1::Session` 暂缺 `compacting` 字段，`compacting` 规则仅在心情引擎单测覆盖）
- [x] `media/v1` 的 `now` 订阅驱动音乐播放心情（有测试）
- [ ] `timers/v1` 实时订阅：当前 `sdk/contracts/` 尚无 `timers/v1` 契约，心情引擎已实现 `Focus`（优先级 60）与映射并有单测，待契约就绪后接入
- [ ] `mood/v1` 对外提供插件心情上报：当前 `sdk/contracts/` 尚无 `mood/v1` 契约，心情引擎已实现插件信号（上限 40、默认 30、过期清理）并有单测，待契约就绪后接入
- [x] 宠物读取中：中心位置留空（有测试）
- [x] 宠物找不到或文件坏：中心静默退回眼睛不报错；设置页注明「已找不到」或读取失败原因（有测试）
- [ ] 岛收起与窄空间让位：中心对齐、4 px 内隐藏且保留占位宽度归主程序 `app/shell`（当前主程序尚未渲染 `island.center/v2`）
- [ ] 精灵图逐帧动画与窗口不可见时暂停动画：当前 `fuyu-view` 尚无 `sprite` 节点，插件通过 `image/v1` 裁切当前心情代表帧并缩放到显示尺寸（不整张解码进插件内存），多帧动画与不可见暂停待 `sprite` 组件就绪后接入
- [ ] 岛关掉时不显示：归主程序 `app/shell`

## 宠物包与安全

- [x] 图片规格：PNG 或 WebP（按文件头识别，不信任扩展名），8 列，9 行或 11 行，每格 192:208；宽不超过 3072 px，文件不超过 4 MB；`pet.json` 不超过 64 KB（有测试）
- [x] 查找顺序：本应用 `pets/<id>/`（含旧版家目录 `pets/`）→ `~/.codex/pets/<id>/` → 旧版已启用插件 `plugins-v3/packages/` 里的 `fuyu.mascots`（每个插件最多 8 只，`kind = "pixel"`，编号 `plugin.<包名>.<编号>`）；重名时先找到的赢，不分大小写（有测试）
- [ ] 新版市场宠物数据包列表：当前 `sdk/` 尚无 `app/market` 数据包查询接口，待接口就绪后接入
- [x] 编号校验：1–64 个 ASCII 字母、数字、`-`、`_`、`.`，不能以 `.` 开头（有测试）
- [x] 图片路径：优先 `spritesheetPath`（必须为同目录安全文件名），不可用时依次回退 `spritesheet.webp`、`spritesheet.png`（有测试）
- [x] 路径安全：编号、清单路径、图片路径均不能逃逸出宠物目录，拒绝符号链接 / junction，仅读取普通文件（有测试）
- [x] 批量扫描使用 `timer::Pace` 分批让出，避免单条消息超计算量（有测试）

## 必须保住的规则

- [ ] 1. 音乐或计时插件关掉时，对应的「忙」马上清掉（22baa3478）：音乐和代理插件关闭清忙已实现并有测试；计时插件待 `timers/v1` 契约
- [x] 2. `pet.json` 和插件 `package.json` 带 UTF-8 BOM 也能读（96fd3fbb8）（有测试）
- [ ] 3. 图案是装饰，永远让位给真内容；藏起来不改岛宽（be1d1c537；归主程序 `app/shell`）
- [ ] 4. 图案对准岛的中线，不是剩余空间的中间（c8c979205、b56429438；归主程序 `app/shell`）
- [x] 5. 编号和清单里的路径不能指到宠物文件夹外面，只读普通文件（有测试）
- [x] 6. 中心图案关着时，左边的水母状态灯照样显示（5077961c9；新版架构上完全独立，互不依赖）

## 界面与通用

- [x] 中英两份文案键一致（`assert_texts` 有测试）
- [x] 设置管理页（`settings.page/v2`）：中英双语、窄窗口结构校验、空状态、加载状态、出错状态、缺失宠物提示、重新扫描（有测试）
- [x] 所有可点击控件和图片都有读屏名字（`fuyu_view::check` 校验通过）
- [x] 随包 5 套自绘 SVG 图案（含水母 8 种心情表情），来源注明在 `README.md`
- [x] `.wasm` 体积控制在 600 KB 内（实测 609,742 字节 / 595.45 KB）

## 旧代码的修复提交

- [x] `22baa3478`（fix(pet): clear the busy state when the music or timer plugin is turned off）：已加条目，音乐/代理关闭立即清忙有测试（计时待 `timers/v1`）
- [x] `96fd3fbb8`（fix(pets): read pet files that start with a byte order mark）：有测试
- [x] `9cf69634d`（fix(pets): compile the test-only spritesheet reader only in tests）：新版没这回事（测试工具放 `tests/`）
- [x] `5077961c9`（fix(center-pattern): show the jellyfish status light on the left without the centre pattern plugin）：新版没这回事（状态灯归主程序/代理插件，与本插件独立）
- [x] `be1d1c537`（fix(island): hide the center pattern when bar items reach it）：已加条目（归主程序 `app/shell`）
- [x] `c8c979205` / `b56429438`（fix(island): center the collapsed center pattern on the island midline）：已加条目（归主程序 `app/shell`）
- [x] `5af04345e`（fix(island): bound resident caches and clean up pending timers）：有测试（单帧 blob 缓存并在切换/停止时释放，定时器复用同一 id）
- [x] `7715f2316`（perf(island): stop idle animations from driving full display refresh rate）：新版没这回事（插件不轮询帧，待主程序 `sprite` 组件在不可见时停帧）

## 大小

`plugin.wasm`：609,742 字节（595.45 KB，低于 600 KB 目标）。

## 真机

- [ ] 真机：待主程序渲染 `island.center/v2` 与 `sprite` 组件后，在收起的岛上验证 5 种内置图案、像素宠物逐帧动画与窄空间让位
- [ ] 真机：在 Windows 和 Mac 上验证 `~/.codex/pets/` 与旧版家目录宠物包的真实扫描和设置迁移
