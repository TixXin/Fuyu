# 原生页面

一块便签板：页面用 TSX 写，在 `page/`；由 NSH 用系统控件画，不带浏览器。便签由插件存，页面只管画。

**还在试用**，Fuyu Next 0.1.5 起支持：打开「开发者模式」，用 `fuyu plugin dev` 加载就能看到。先装 NSH 的命令行 0.12.0，办法见[开发指南](../../GUIDE.md#用原生页面画窗口)。

- 清单给普通窗口写了 `native_page`，指向源码 `page/main.tsx`，`fuyu plugin build` 把它编进包里。还写了 `page_by_choice`，所以默认由浮屿画 `view`，用户在插件详情里打开「用原生页面」才换。
- `page/fuyu.ts` 是页面和插件说话的小模块，由 `fuyu plugin build` 放进去，不要改：`fuyu.send(值)` 发给插件，`fuyu.on(函数)` 收，`fuyu.look` 是现在的深浅、语言和颜色，换了会跟着变。插件那头和网页窗口一样，用 `page_message` 和 `send_to_page`。
- 颜色用 `bg-background`、`text-foreground`、`bg-primary` 这些类名，跟着浮屿的配色变。
- 关掉窗口页面就没了，所以要留的东西都发给插件存。

A note board drawn natively by NSH. The page is TSX in `page/`, built into the package by `fuyu plugin build`; the plugin keeps the notes. Fuyu Next has native pages from 0.1.5, on trial: only official plugins and ones loaded in developer mode get them, others draw the plugin's `view`.
