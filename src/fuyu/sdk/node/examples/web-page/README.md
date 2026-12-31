# 网页窗口

一块便签板：页面是普通的 HTML、CSS 和 JS，放在 `assets/page/`；便签由插件存，页面只管画。

- 清单给普通窗口写了 `page`，窗口里就是这个网页。
- 页面用 `fuyu.send(值)` 发消息，插件从 `IslandV1.events.page_message` 收；插件用 `send_to_page` 回。
- 页面颜色用 `--fuyu-*` 变量，跟着浮屿的深浅和强调色变。
- 关掉窗口页面就没了，所以要留的东西都发给插件存。

A note board. The page is plain HTML in `assets/page/`; the plugin keeps the notes. Set `page` on a normal window, talk with `fuyu.send` and `fuyu.on`, and colour it with the `--fuyu-*` variables.
