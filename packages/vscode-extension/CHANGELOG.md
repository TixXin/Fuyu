# Changelog

## 0.4.0

- Helps you write Fuyu plugins: completion, hover text and checks for the `fuyu` section of a plugin's `package.json` (the same schema `fuyu-plugin check` uses; other `package.json` files are left alone), snippets for the host part (`fuyu-host`, `fuyu-handle`, `fuyu-publish`, `fuyu-command`, `fuyu-service`, `fuyu-test`) and the window part (`fuyu-page`, `fuyu-collapsed`, `fuyu-settings`, `fuyu-window`, `fuyu-render`), a "Fuyu: attach to the plugin host" debug configuration for `fuyu-plugin dev --inspect`, and the command "Fuyu: Check plugin", which puts the result of `fuyu-plugin check` in the Problems panel (`fuyu.checkOnSave` runs it on save).

## 0.2.0

- Published as `tixxin.fuyu` after FocuSD Island was renamed Fuyu. The old extension, `tixxin.focusd-island`, keeps working with older islands.

## 0.1.0

- Show the terminal running a Claude Code or Codex session when FocuSD Island asks for it.
