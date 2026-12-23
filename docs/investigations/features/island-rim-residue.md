# 收起后岛右侧的细竖线和右下角色块（C343，#2446）

Windows 上用液态玻璃、超椭圆圆角和流光描边时，有用户看到岛收起后右侧留下一条细竖线，右下角外面留下一小块描边颜色。**还没有重现，原因没有定，描边没有改。** 这里记量到的事实、试过的条件和下一步，免得重做。

## 截图里量到的

- 三张截图都是 100% 缩放：岛高 38 像素，和 CSS 尺寸一致。和 125% / 150% 缩放无关。
- 岛宽 80 像素。左边框的第一列到右边框的最后一列正好 80 列，左右对称；竖线在右边框**外面**紧挨着的那一列。
- 竖线从岛顶直到岛底，粗细不变，到圆角处也不收。所以它不是大一圈的旧描边留下来的（旧描边在圆角处会弯进去），更像是描边的渐变有一列没有被 `clip-path` 裁掉。
- 岛外的色块是直角的 L 形，也不是描边圈的形状。
- 竖线和旁边当时的描边颜色不同，是流光转到另一个位置时的颜色，看起来画错之后没有再被重画。
- 只出现在右边和下边。

描边由 `IslandOutline.css` 的 `.island::after` 画：一张圆锥渐变，用 `clip-path: shape()` 裁成一圈，路径由 `islandOutline.ts` 生成。`.island__glass-rim` 在支持 `shape()` 的 WebView2 里是 `display: none`，与此无关。

## 试过，没有重现

探针 `scripts/regression/rim-residue-probe.mjs` 用无头 Edge 反复开合「流彩极光」主题的岛，每次收起后截图，检查两件事：强制重画前后有没有差别（留下来的旧像素），岛外左右是不是对称（一直画错的一列）。每组开合 8 次，Edge 159，全部 0 次：

| 条件 | 说明 |
|---|---|
| Skia Graphite（Direct3D 11） | NVIDIA 显卡上的默认 |
| Skia Ganesh | `--disable-features=SkiaGraphite`，在同一块 NVIDIA 显卡上 |
| Graphite 加抗锯齿采样 0 或 8 | `--gpu-rasterization-msaa-sample-count` |
| 软件渲染 | 无头 Edge 不接受 `--use-angle=warp`、`gl`、`d3d9` 做合成，三者都退回软件 |
| 岛宽 80、82；100% 缩放 | 岛宽 81、125%、150% 和几种动效在较早一版探针里也是 0 |

对照：在同一位置放一条假竖线（`plant=1`），六组都是 8/8 抓到，两项检查都会报。

探针看不到的：

- 把画面送上屏幕那一步。无头 Edge 没有启用直接合成（Direct Rendering Display Compositor: Disabled），真窗口里的局部交换不在内。
- 别的显卡和驱动。Chromium 在 NVIDIA 上默认用 Graphite，别家显卡不一定，裁剪走的是另一套代码；报告人的显卡型号还不知道。

另外查到、和残影有没有关系没有验证：圆角 26 及以上时，收起后上下圆角之和大于岛高 38，描边路径会自己交叉。

## 怎么跑探针

```bash
pnpm heavy -- node scripts/regression/rim-residue-probe.mjs
```

| 环境变量 | 作用 |
|---|---|
| `RIM_CASES` | 逗号分开的 `缩放@页面参数`，例如 `1@width=80,1.25@motion=lively`；`1@width=80&plant=1` 是对照 |
| `RIM_FLAGS` | 用 `\|` 分开的几组浏览器参数，每组开一个浏览器，空的一组是默认 |
| `RIM_CYCLES` | 每组开合次数，默认 8 |
| `RIM_PARALLEL` | 同时开几个浏览器，默认 3 |

`RESULT` 行里 `stale` 是有旧像素的次数，`uneven` 是左右不对称的次数；有问题的截图在 `node_modules/.cache/rim-residue/`。它不在回归页清单里，CI 不跑：现在的结果都是 0，没有修复可以守。
