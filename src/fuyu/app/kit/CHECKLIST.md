# kit：行为清单

出处 `docs/architecture/rust-rewrite/shell.md`「3. 外观主题」和 `docs/architecture/rust-rewrite/features/media-messages.md` 的字体一节。勾上的有测试。

## 字体（排在下一批）

- [ ] 上传的字体：从文件加载（ttf、otf，一个最大 32 MB）。导入和名单归 `app/market`，加载归 `app/kit`。搬家只记了旧版选中的编号（外观设置的 `custom_font`），字体文件本身没搬
- [ ] 像素字体：旧版随包带的是 woff2，界面库能不能直接读没核实；要换一份 ttf 或 otf 放进 `app/assets`。没有它时设置里不新给这一项，旧版选过的人还看得到
