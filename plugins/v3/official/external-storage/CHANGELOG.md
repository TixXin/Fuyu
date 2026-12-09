# 更新记录 · Changelog

## 1.0.1

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.0.0

- 首个版本：支持插入 U 盘或移动硬盘时上岛弹出「是 / 否 / 稍候提醒」询问卡片（选「否」在拔出前不再打扰），在岛内浏览子目录、返回上级、重命名、复制/剪切/粘贴、删除（支持二次确认）、打开或在文件夹中显示、原生拖出到资源管理器/访达/微信、加入文件中转以及安全弹出；兼顾 Windows（`WM_DEVICECHANGE` + `Shell.Application`）与 macOS（`/Volumes` + `diskutil`）。

- Initial release: prompts on the island ("Yes / No / Remind later") when a USB drive or external disk is inserted (staying quiet until unplugged when "No" is chosen), browses subdirectories with breadcrumbs and up navigation, supports rename, copy/cut/paste, delete (with confirmation), open/reveal in folder, native drag-out to Explorer/Finder/WeChat, Send to File shelf, and safe eject on both Windows (`WM_DEVICECHANGE` + `Shell.Application`) and macOS (`/Volumes` + `diskutil`).
