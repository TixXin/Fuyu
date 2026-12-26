# 计数器 / Counter

点击按钮，次数加一。停用后再启用，可以从主程序交回的状态继续计数。入口在 `src/index.ts`，文字在 `text/zh.toml` 和 `text/en.toml`。发布前把 `package.json` 里的名字和仓库地址改成自己的。

Click the button to add one. When Fuyu restores the saved state, counting resumes. Edit `src/index.ts` and the two files in `text/`. Set your own package name and repository before publishing.

```sh
npm install --ignore-scripts
fuyu plugin check
fuyu plugin build
```

只在开发机安装工具。输出目录是 `target/fuyu/` 下与插件同名的文件夹。

Install tools on the development machine only. Look under `target/fuyu/` for the folder named after your plugin.
