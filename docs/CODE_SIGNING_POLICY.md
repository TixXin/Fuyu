# 代码签名政策 · Code Signing Policy

[简体中文](#简体中文) | [English](#english)

---

## 简体中文

本文件说明 **浮屿 / Fuyu**（仓库 [`TixXin/fuyu`](https://github.com/TixXin/fuyu)，许可证 [AGPL-3.0](../LICENSE)）的 Windows 代码签名政策、团队角色、人工审批流程以及隐私与联网行为披露。

> **当前状态**：浮屿正在为申请 **SignPath Foundation** 免费开源代码签名计划做前置准备（见 [#1654](https://github.com/TixXin/fuyu/issues/1654)）。在正式获批并启用签名工作流之前，GitHub Releases 发布的 Windows 安装包仍为未签名构建。
>
> 正式获批并启用签名后，适用以下致谢声明：
> **Free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).**

### 1. 签名范围与构建完整性

仅对由 `TixXin/fuyu` 官方 GitHub Actions 发布工作流从受保护的发布提交（tag / commit）干净构建出的 Windows 发布产物申请签名：

| 产物 | 是否计划由 SignPath 签名 | 说明 |
|---|---|---|
| 主程序（`fuyu.exe`）与命令行工具（`fuyu-cli.exe`） | 是 | 由 GitHub Actions Windows runner 从仓库源码构建 |
| NSIS 安装包（`Fuyu_<version>_x64-setup.exe`） | 是 | 官网与 GitHub Releases 提供的默认安装程序 |
| MSI 安装包（`Fuyu_<version>_x64_en-US.msi`） | 是 | 企业 / 静默部署用 Windows Installer 安装包 |
| 便携版压缩包（`Fuyu_<version>_x64-portable.zip`） | 归档本身不签名 | 归档内包含主程序与资源文件，zip 归档本身不适用 Authenticode 签名 |
| Microsoft Store 渠道（MSIX） | 否（由微软商店签名） | 提交未签名 MSIX，由 Microsoft Store 负责签名与分发 |
| macOS 安装包（`.dmg` / `.app`） | 否 | 0.3.18-beta.1 起用 Apple 的 Developer ID Application 证书签名并经 Apple 公证，和 Windows 的流程分开 |
| 本地开发构建、PR 预览产物、第三方插件（`.fuyu`） | 否 | 不进入官方发布签名流程 |

**签名与更新校验顺序**：

1. GitHub Actions 在干净的 `windows-latest` 环境完成编译与打包，不把任何代码签名私钥存放在源码仓库、CI Secrets 或维护者本地电脑中；证书私钥完全托管于 SignPath 硬件安全模块（HSM）。
2. SignPath 审批通过并签回最终 Windows 安装包后，才基于**签回后的最终文件**生成 Tauri 更新器 `.sig` 签名、`latest.json` 与 `SHA256SUMS.txt`，避免先签更新校验再做 Authenticode 签名导致哈希失配。
3. 即使启用代码签名，Windows SmartScreen 提示仍取决于签名证书与安装包的下载信誉积累，本项目不向用户作出“签名后一定不再出现任何 SmartScreen 提示”的承诺。

### 2. 团队角色与审批机制

本项目的代码编写、审查与发布签名审批角色划分如下：

| 角色 | 成员（GitHub 账号） | 职责 |
|---|---|---|
| **Authors / Committers**（作者与提交者） | [`TixXin`](https://github.com/TixXin)、[`ShengLin1001`](https://github.com/ShengLin1001) 及通过 PR 经审查合入的开源贡献者 | 编写功能、修复与文档，经 Pull Request 与自动化 CI 检查后合入 `main` |
| **Reviewers**（审查者） | [`TixXin`](https://github.com/TixXin)、[`ShengLin1001`](https://github.com/ShengLin1001) | 审查外部与内部 Pull Request、依赖升级、构建脚本及 `.github/workflows/` 工作流变更 |
| **Approvers**（签名审批人） | [`TixXin`](https://github.com/TixXin) | 在 SignPath 控制台核对 GitHub Actions 运行记录、源码 commit/tag、产物清单与哈希后，逐次人工批准正式发布签名请求 |

安全要求：

- 所有维护者与审批人账号在 GitHub 与 SignPath 均强制启用多因素认证（MFA）。
- 仅接受来自本仓库官方 GitHub Actions 发布工作流的签名请求，拒绝本地手工上传的二进制。
- 对构建流程、发布脚本及 CI 工作流（`.github/`、`scripts/release/`）的变更均须维护者人工审核后方可合入。

### 3. 隐私政策与完整联网行为披露

浮屿是本地优先的桌面效率工具：**不收集、不上传任何遥测数据、使用统计、广告标识或用户隐私内容**，不含任何隐藏后台上报、广告植入或绕过操作系统安全机制的行为。所有第三方账号令牌与密码均仅保存在本机系统凭据管理器（Windows 凭据管理器 / macOS 钥匙串），不会写入日志或发送给项目方。

以下是应用在默认状态与用户主动启用后可能发起的全部网络请求：

#### 默认联网行为

1. **应用内自动更新检查与下载**（安装版默认开启，便携版关闭）：向 `https://fuyu.tix.xin/api/update/`、`https://github.com/TixXin/fuyu/releases/` 或用户配置的镜像站拉取 `latest.json` 与安装包，用于检查新版本与校验签名更新；请求不附带个人身份或设备追踪信息。用户可在「设置 → 关于 / 更新」中关闭自动检查。
2. **在线歌词查询**（开启音乐与歌词功能且当前有媒体播放时）：仅发送当前曲目的歌名、歌手、专辑与时长至用户启用的歌词来源（如 LRCLIB 等公开接口），用于匹配 LRC 歌词。

#### 仅在用户主动触发或配置后发起的可选联网行为

1. **插件市场与主题市场**：仅在用户打开市场浏览、安装/更新插件或主题，或开启已安装插件自动更新时，访问 [`TixXin/fuyu-plugins`](https://github.com/TixXin/fuyu-plugins) 索引及对应版本静态资源（经索引哈希校验）。第三方与官方插件如需联网，必须在插件清单 `fuyu.network` 中显式声明域名。
2. **邮箱新邮件提醒**：仅在用户配置邮箱账号后，直接连接用户选择的 IMAP/SMTP 服务器（如 QQ 邮箱、网易、Gmail、Outlook 或自定义邮箱服务器），不经项目方中转。
3. **翻译与 AI 问答 / 改写**：仅在用户主动发起翻译或问答时，连接用户选择的翻译接口、用户自填 API Key 的模型服务或本机模型服务。
4. **日历订阅（ICS / CalDAV）**：仅连接用户主动添加的日历订阅地址或 CalDAV 服务器。
5. **跨设备同步**：仅在用户开启并配置后，连接用户自备的 WebDAV 服务器或局域网配对设备。
6. **离线语音识别模型下载**：仅在用户于语音输入设置中主动点击下载时，拉取开源 `sherpa-onnx` 运行时与语音模型包并校验 SHA-256。
7. **AI Agent 用量查询、远程会话与手机推送**：仅在用户显式启用相关功能并配置对应账号、SSH 主机或推送通道后发起直连请求。

### 4. 安全问题报告

如发现与签名、构建供应链、更新校验或应用安全相关的漏洞，请通过 GitHub 仓库的 [Security Advisories](https://github.com/TixXin/fuyu/security/advisories) 私密报告，或在非敏感场景下提交 [Issue](https://github.com/TixXin/fuyu/issues)。

---

## English

This document describes the Windows code signing policy, governance roles, manual approval process, and complete network/privacy disclosure for **Fuyu** (repository [`TixXin/fuyu`](https://github.com/TixXin/fuyu), licensed under [AGPL-3.0](../LICENSE)).

> **Current status**: Fuyu is preparing its application for the **SignPath Foundation** free open-source code signing program (tracked in [#1654](https://github.com/TixXin/fuyu/issues/1654)). Until the application is approved and the signing integration is enabled, Windows installers published on GitHub Releases remain unsigned.
>
> Once approved and active, the following attribution applies:
> **Free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).**

### 1. Signing Scope & Build Integrity

Code signing will apply exclusively to official Windows release artifacts built cleanly by GitHub Actions from protected release commits/tags in `TixXin/fuyu`:

| Artifact | Intended for SignPath Signing | Notes |
|---|---|---|
| Main executable (`fuyu.exe`) and CLI (`fuyu-cli.exe`) | Yes | Built from repository source on GitHub-hosted Windows runners |
| NSIS installer (`Fuyu_<version>_x64-setup.exe`) | Yes | Standard installer distributed via the website and GitHub Releases |
| MSI installer (`Fuyu_<version>_x64_en-US.msi`) | Yes | Windows Installer package for enterprise / silent deployment |
| Portable archive (`Fuyu_<version>_x64-portable.zip`) | Archive itself unsigned | Contains built binaries and resources; zip archives do not carry Authenticode signatures |
| Microsoft Store package (MSIX) | No (signed by Microsoft Store) | Unsigned MSIX submitted to and signed by Microsoft Store |
| macOS bundles (`.dmg` / `.app`) | No | Signed with an Apple Developer ID Application certificate and notarized by Apple since 0.3.18-beta.1, separately from the Windows workflow |
| Local dev builds, PR previews, third-party plugins (`.fuyu`) | No | Excluded from official release code signing |

**Signing and updater verification order**:

1. Official Windows artifacts are built cleanly on `windows-latest` in GitHub Actions. No Authenticode certificate or private key is ever stored in this repository, CI secrets, or maintainer machines; signing keys remain inside SignPath's HSM.
2. After SignPath approves and returns the signed Windows installers, Tauri updater `.sig` files, `latest.json`, and `SHA256SUMS.txt` are generated from the **final signed installers**, guaranteeing that updater signatures match the Authenticode-signed downloads.
3. Code signing does not guarantee the immediate absence of Windows SmartScreen warnings, which also depend on download reputation over time.

### 2. Team Roles & Approval Process

| Role | Members (GitHub) | Responsibilities |
|---|---|---|
| **Authors / Committers** | [`TixXin`](https://github.com/TixXin), [`ShengLin1001`](https://github.com/ShengLin1001), and open-source contributors via reviewed PRs | Develop features, fixes, and docs merged to `main` via Pull Requests with automated CI checks |
| **Reviewers** | [`TixXin`](https://github.com/TixXin), [`ShengLin1001`](https://github.com/ShengLin1001) | Review internal and external PRs, dependency updates, release scripts, and `.github/workflows/` changes |
| **Approvers** | [`TixXin`](https://github.com/TixXin) | Manually review each release signing request in SignPath—verifying the GitHub Actions run, commit/tag, artifact list, and hashes—before approving |

Security controls:

- Multi-factor authentication (MFA) is mandatory on GitHub and SignPath for all maintainers and approvers.
- Signing requests are accepted only from official GitHub Actions release workflows in `TixXin/fuyu`; locally uploaded binaries are never signed.
- Any changes to build scripts or CI workflows (`.github/`, `scripts/release/`) require manual maintainer review before merging.

### 3. Privacy Policy & Network Activity Disclosure

Fuyu is a local-first desktop utility. **This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it**, except for the standard update check and explicitly enabled features listed below. Fuyu includes **no telemetry, analytics, advertising trackers, or hidden background reporting**, and does not bypass OS security controls. All user credentials and API keys are stored solely in the OS credential store (Windows Credential Manager / macOS Keychain).

#### Default Network Activity

1. **In-app update check and download** (installed builds only; disabled in portable builds): fetches `latest.json` and release installers from `https://fuyu.tix.xin/api/update/`, `https://github.com/TixXin/fuyu/releases/`, or user-configured download mirrors. No user identifiers or telemetry are transmitted. Automatic checks can be disabled in Settings.
2. **Online lyrics lookup** (when music/lyrics display is active during playback): sends only the currently playing track title, artist, album, and duration to enabled public lyrics providers (such as LRCLIB) to fetch synced LRC lyrics.

#### Optional Network Activity (Disabled Until Configured or Triggered by the User)

1. **Plugin Market & Theme Market**: accessed when browsing, installing, or updating plugins/themes from [`TixXin/fuyu-plugins`](https://github.com/TixXin/fuyu-plugins) with hash-verified manifests and packages. Plugins that access the network must declare their domains in `fuyu.network`.
2. **Mail notifications**: connects directly to the user's configured IMAP/SMTP server (QQ Mail, NetEase, Gmail, Outlook, or custom server) without proxying through any project server.
3. **Translation & AI Ask / Rewrite**: connects only to user-selected translation services, user-configured model endpoints/keys, or local models when explicitly invoked.
4. **Calendar subscriptions (ICS / CalDAV)**: connects only to user-added calendar URLs or CalDAV servers.
5. **Cross-device sync**: connects only to a user-configured WebDAV server or paired LAN devices.
6. **Offline voice recognition packs**: downloads open-source `sherpa-onnx` runtime and speech model packs with SHA-256 verification only when clicked by the user.
7. **AI Agent usage, remote sessions, and phone push**: connects only when explicitly enabled and configured by the user (quota APIs, SSH hosts, or push relays).

### 4. Security Reporting

To report security vulnerabilities related to code signing, build supply chain, update verification, or the application itself, please open a private report via GitHub [Security Advisories](https://github.com/TixXin/fuyu/security/advisories), or file an [Issue](https://github.com/TixXin/fuyu/issues) for non-sensitive topics.
