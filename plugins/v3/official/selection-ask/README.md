# 选中文字问 AI · Ask AI about selection

在任意应用里选中一段文字，按 **Ctrl+Alt+D**，浮屿的岛上就打开「选中文字问 AI」页面：AI 先解释这段文字，你还可以一键改成翻译、总结，或者在输入框里就这段文字自己提问。

- **用哪个 AI**：「设置 → AI 服务」里选的服务和模型；没设置时页面会提示去设置。
- **怎么读选中文字**：通过实验接口 `selection/v1`。先用系统的无障碍接口（Windows 的 UI Automation、Mac 的辅助功能）读；读不到时模拟一次复制，读完立刻把剪贴板还原。密码框、密码管理器和系统授权窗口一律不读。
- **授权**：装好后要在 设置 → 插件 → 选中文字问 AI 里授权「选中文字」，默认关；那里也列出最近的读取记录，随时可以撤销。Mac 上浮屿还需要「辅助功能」权限。
- **快捷键**：默认 Ctrl+Alt+D，可在 设置 → 快捷键 里改；也能在快速面板里搜「选中文字问 AI」运行。
- **联网**：插件自己不联网，问题经浮屿的 AI 服务发给你选的模型。

这是实验插件：用到的 `selection/v1` 还在实验阶段，所以暂不上架市场，两台机器验过后转正。

---

Select some text in any app and press **Ctrl+Alt+D**: the "Ask AI about selection" page opens on Fuyu's island and AI explains the text. One click switches to translating or summarizing it, or type your own question about it.

- **Which AI**: the service and model chosen in Settings → AI services; the page tells you when none is set up.
- **How the selection is read**: through the experimental `selection/v1` service. It asks the system accessibility API first (UI Automation on Windows, Accessibility on Mac); if that finds nothing it copies once and puts your clipboard back right after. Password fields, password managers and system prompts are never read.
- **Permission**: after installing, grant "Selected text" in Settings → Plugins → Ask AI about selection; it is off by default. Recent reads are listed there and you can revoke it at any time. On Mac, Fuyu also needs the Accessibility permission.
- **Shortcut**: Ctrl+Alt+D by default, change it in Settings → Shortcuts, or run "Ask AI about selection" from the quick panel.
- **Network**: the plugin itself goes online for nothing; the question goes to your chosen model through Fuyu's AI service.

This plugin is experimental: `selection/v1` is still an experimental service, so the plugin stays out of the market until it has been checked on both platforms.
