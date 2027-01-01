# 原生页面

一块便签板：页面用 TSX 写，在 `page/`；由 NSH 用系统控件画，不带浏览器。便签由插件存，页面只管画。

**还在试用，只有开发版认它**：`pnpm dev:next --page` 会连同页面小程序一起编。正式版照旧画插件的 `view`。

- 清单给普通窗口写了 `native_page`，指向编好的脚本 `assets/board/main.js`。还写了 `page_by_choice`，所以默认由浮屿画 `view`，用户在插件详情里打开「用原生页面」才换。
- `page/fuyu.ts` 是页面和插件说话的小模块：`fuyu.send(值)` 发给插件，`fuyu.on(函数)` 收，`fuyu.look` 是现在的深浅、语言和颜色，换了会跟着变。插件那头和网页窗口一样，用 `page_message` 和 `send_to_page`。
- 颜色用 `bg-background`、`text-foreground`、`bg-primary` 这些类名，跟着浮屿的配色变。
- 关掉窗口页面就没了，所以要留的东西都发给插件存。
- `main.js` 是用 NSH 0.12.0 的打包器从 `page/main.tsx` 生成的，不要手改。改了 `page/` 现在要自己重新生成，`fuyu plugin build` 还不会做这一步。

A note board drawn natively by NSH. The page is TSX in `page/`, built into `assets/board/main.js`; the plugin keeps the notes. Only development builds started with `pnpm dev:next --page` show it, others draw the plugin's `view`.
