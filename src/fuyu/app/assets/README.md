# assets

应用图标、托盘图标、字体和随包的精灵图。

`icons/lucide.tsv` 是全部内置图标，一行一个：名字、制表符、SVG 里面的图形，按名字排好序。换 lucide 的版本后跑 `node src/fuyu/app/assets/icons/generate.mjs` 重新生成，别手改。画的时候由 `kit` 的 `icon` 套上外框。许可是 ISC，见 `icons/LICENSE-lucide`。
