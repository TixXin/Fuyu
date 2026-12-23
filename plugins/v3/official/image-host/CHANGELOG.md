# 更新记录 · Changelog

## 1.0.6

- 修复：文件一时读不出或损坏时，你填的存储地址会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。
- 存储地址等设置没存上时，输入框会留着你填的内容，不再变回原来的。

- Fixed: the storage address you entered could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.
- When the storage address or another setting can't be saved, the box keeps what you typed instead of going back.

## 1.0.5

- 电脑时间差得太多被服务器拒绝时，直接提示校准系统时间，不再说成密钥不对。
- 粘贴密钥时带进来的空格和看不见的字符会自动去掉；密钥 ID 里有别的非法字符时提示检查密钥，不再说成连不上网络。

- When the server refuses an upload because this computer's clock is off, the message now says to sync the system time instead of blaming the keys.
- Spaces and invisible characters pasted along with a key are removed; any other invalid character in the key ID is reported as a key problem instead of a network failure.

## 1.0.4

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports.

## 1.0.3

- 保存存储设置时改为经临时文件原子替换写入 `config.json`；写入失败时不再静默吞掉错误，会回滚输入框并在设置页显示具体原因。

- Write `config.json` atomically via a temporary file and surface write failures in the settings UI with field rollback instead of silently swallowing errors.

## 1.0.2

- 改为按需激活并在闲置 15 分钟后休眠（`activation: ["extends:screenshot.actions/v1"]`、`idleUnload: "15m"`）：仅在截图动作或打开设置页时唤醒，闲置后释放宿主内存。
- 需要浮屿 0.3.18-beta.1 或更新的版本，更早的浮屿继续用上一版。

- Switched to on-demand activation with 15-minute idle unload (`activation: ["extends:screenshot.actions/v1"]`, `idleUnload: "15m"`): wakes only for screenshot actions or settings, freeing host memory when idle.
- Needs Fuyu 0.3.18-beta.1 or later; older Fuyu stays on the previous version.

## 1.0.1

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.0.0

首个版本。截图卡片和截图历史上多一个「上传图床」：把截图传到你自己的 S3 兼容存储（Cloudflare R2、Amazon S3、阿里云 OSS、腾讯云 COS 或本机的 MinIO），并复制链接或 Markdown。密钥存在系统凭据里。

First release. Screenshot cards and the screenshot history get an Upload button: it sends the screenshot to your own S3-compatible storage (Cloudflare R2, Amazon S3, Alibaba Cloud OSS, Tencent Cloud COS or MinIO on this computer) and copies the link or Markdown. The keys are kept in the system credential store.
