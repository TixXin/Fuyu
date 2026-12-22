# 桌面组件的卡片外观

卡片的材质（经典、液态玻璃、背景图、无框透明）和一键风格都在卡片自己的外观浮层里换，每张卡片各存各的。容器协议见 [desktop-widget-container.md](../architecture/plugins/desktop-widget-container.md)，数据格式见 [storage-keys.md](../architecture/contracts/storage-keys.md) 的 `fuyu-desktop-widgets`。

## 一键风格（#2355）

浮层最前面一排，两套，都不是默认：

| 风格 | 底 | 套用时写入 |
|---|---|---|
| iOS 实底 `ios-solid` | 浅色主题近白，深色主题深灰，阴影很轻 | `solid`，不透明度 100 |
| iOS 玻璃 `ios-glass` | 液态玻璃加顶部柔光、边缘高光和底部暗边 | `liquid-glass`，不透明度 26，模糊 20 |

- **一套风格 = 一条 `preset` 加上原有的材质、不透明度、模糊**：滑条照常微调，不会退出风格；点任何一种材质就退出，还是预设原值的不透明度和模糊一起清掉，回到跟随全局的样子。
- **底色从用户的面板底色调出来**（`--desktop-card-base` 混 `--ios-card-lift`），不写死黑白，这样自定义底色和字色仍然配得上。颜色都在 `src/desktop/ui/styles/tokens.css` 的 `--ios-*`，深浅各一份。
- **玻璃的可读性靠补底，不靠限制滑条**：按卡片背后那块壁纸的明暗算出最少要多厚的底（和岛的壁纸毛玻璃同一个算法），垫在用户调的那层下面；读不到壁纸时按一半补。普通液态玻璃的不透明度封顶 56%，这一套不封顶。
- **圆角**：支持 `corner-shape: squircle` 的 WebView 用连续圆角（34px），不支持的（包括 macOS 的 WebKit）用 24px 普通圆角。
- **内边距**：240×160 及以上用 16 / 14，更小的卡片保持 14 / 12，内容区不变窄。
- 声明了 `allowCustomBackdrop: false` 的组件只给「iOS 实底」，锁了外壳的组件两套都不给。
