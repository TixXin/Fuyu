# 官方托管中继上线清单

这份清单写的是「对外开放官方托管中继和官方推送网关」之前，需要你（用户）亲自做或点头的每一步。代码已经就绪（任务 E113.19.9），但服务器、域名、证书、苹果推送密钥都还没有动，官方地址常量也还是空的，所以 App 和插件里现在看不到任何「官方托管」的东西。

仓库里不写真实地址。下面的 `<...>` 都是你自己的值，只放在你的服务器、密码管理器和 `.env` 里。

先看两份说明：[packages/mobile-relay/OFFICIAL.md](../../../packages/mobile-relay/OFFICIAL.md)（运行方式、限额、监控、部署、压测数字）和 [docs/architecture/plugins/mobile-push.md](../../architecture/plugins/mobile-push.md)（推送的威胁模型）。

## 一、要你点头的几件事

- [ ] **先免费，不开账号、不收费、App 里不出现购买或会员字样**（已定，代码就是这样做的）。
- [ ] **默认开不开**：现在的做法是，官方地址填上以后，**新装**的手机桥「中继」和「推送网关」默认选「官方托管」，**已经配置过的老用户**不会被改（填过推送网关的算「自建」，没填的算「不用」，中继保持原来的选择）。如果你想改成新装也默认「不用」，改 `plugins/v3/official/mobile-bridge/src/model.ts` 里 `DEFAULT_CONFIG` 的 `relayMode` 和 `pushMode` 两行。
- [ ] **限额数字**：`OFFICIAL.md` 里的表。上线后看一周监控再调，不用现在定死。
- [ ] **开放时间**：App 里「官方托管」选项和手机桥里的选项，只在你把官方地址填进 `packages/mobile-client/src/hostedRelay.mjs` 的 `OFFICIAL_RELAY_URL` 之后才出现。这一步最后做。

## 二、服务器

1. 选一台服务器。推荐规格：1 核 CPU、1 GB 内存、20 GB 磁盘以上，Linux，能装 Docker 和 Docker Compose。见 OFFICIAL.md 的「一台小服务器能带多少用户」。放哪里：
   - 面向中国大陆用户并且服务器在大陆内：域名必须先完成**备案（ICP）**才能开放，通常要几周；还要考虑苹果推送服务（APNs）在大陆机房的连通性。
   - 服务器在境外（比如香港、新加坡、美国西海岸）：不用备案，但大陆用户的延迟和稳定性要自己测。
   - 这个决定会影响合规和用户体验，请你来定。
2. 在服务器上装 Docker 和 Compose（按你所用系统的官方文档装）。
3. 防火墙只放行 80 和 443（TCP，443 还要 UDP）和你自己的 SSH 端口。**不要**放行中继的 8787 和指标的 9464：覆盖文件已经让 8787 只绑 `127.0.0.1`，指标端口不发布。
4. 建一个只有部署用户能读的目录放密钥（下面叫 `<密钥目录>`），权限 `700`。

## 三、域名和证书

1. 选一个域名，比如一个专门给中继用的子域名（`<中继域名>`）。**不要**用主站域名下已经在跑别的服务的名字。
2. 在你的域名服务商那里把 `<中继域名>` 的 A 记录（有 IPv6 就再加 AAAA）指向服务器公网 IP。我不会替你改 DNS。
3. 证书：Caddy 会在第一次部署后自动向证书机构申请和续期，前提是 80、443 能从公网访问、域名已经指过来。不用手动操作。
4. 域名生效后，才在服务器的 `.env` 里写 `FUYU_RELAY_DOMAIN=<中继域名>`。

## 四、密钥和凭据（都只放在 `<密钥目录>`，不进 git、不发给任何人）

1. **推送凭据加密口令** `grant_secret`：至少 32 个字符。在服务器上生成：`openssl rand -base64 48 > <密钥目录>/grant_secret`，权限 `600`。丢了或换了会让所有手机的登记作废（见 OFFICIAL.md 的轮换步骤，换之前先做轮换）。
2. **苹果推送密钥 `.p8`**（iOS 锁屏提醒必需，需要付费的苹果开发者账号，账号的事见 `docs/research/platform/mobile-app-accounts-and-costs.md`）：
   1. 登录苹果开发者网站，进入 Certificates, Identifiers & Profiles，选 Keys，点加号。
   2. 勾选 Apple Push Notifications service (APNs)，起个名字，继续并下载 `.p8` 文件。**只能下载一次**，立刻放进密码管理器和备份。
   3. 记下页面上的 **Key ID**；Team ID 在账号的 Membership 页面。
   4. App 的 Bundle ID 就是推送主题（topic），填 `FUYU_APNS_TOPIC`（现在的 App 用的是 `com.tixxin.fuyu.mobile` 的话照 `app.config.ts` 为准）。
   5. 把文件放到 `<密钥目录>/apns.p8`，权限 `600`；`.env` 里填 `FUYU_APNS_KEY_ID`、`FUYU_APNS_TEAM_ID`、`FUYU_APNS_TOPIC`。沙盒和正式环境由手机登记时自己说明，不用另配。
   - 苹果「公证」和上架的进展见 `docs/releases/mobile/` 里的其他文件和 `docs/research/platform/` ，这里不重复。
3. **安卓推送（可选）**：在 Firebase 控制台给项目建服务账号密钥（JSON），保存为 `<密钥目录>/fcm.json`。不做安卓就不放这个文件，同时把 `docker-compose.official.yml` 里 `FUYU_FCM_SERVICE_ACCOUNT_PATH` 那行删掉（路径指向的文件不存在中继会拒绝启动，这是故意的，防止配置写错了没人发现）。
4. 复制 `packages/mobile-relay/.env.official.example` 成服务器上的 `.env`，填上面几项和 `FUYU_SECRETS_DIR=<密钥目录>`。

## 五、第一次部署（先在没有任何用户的状态下试）

1. 在你的电脑上先看计划：
   ```bash
   FUYU_DEPLOY_HOST=<用户@服务器> FUYU_DEPLOY_DIR=<服务器上的目录> packages/mobile-relay/deploy/deploy-official.sh
   ```
   不加 `--apply` 只打印要做的事，不连服务器。
2. 确认无误后加 `--apply`。第一次会比较慢（构建镜像、申请证书）。
3. 验证：
   - 浏览器或 `curl https://<中继域名>/healthz` 返回 `"mode":"official"`、`"ok":true`、`push.apns` 为 `true`。
   - `deploy-official.sh --status --apply` 里监控检查输出 `OK`。
   - 用一台测试手机和一台测试电脑，在电脑手机桥里选自建中继填 `wss://<中继域名>/ws`（官方地址常量还没填，所以还不能选官方托管），配对、发消息、收一条审批锁屏提醒。
4. 把监控加进服务器的定时任务（每 5 分钟）：`docker compose ... exec -T relay node tools/check.mjs --url=http://127.0.0.1:9464 --state=/data/check-state.json`，退出码非 0 时通知你（邮件或你常用的通知渠道，由你定）。
5. 试一次回滚：`deploy-official.sh --rollback --apply`，确认能回来，再重新部署。

## 六、合规要点（我不是律师，下面是需要你确认的清单）

- [ ] **隐私政策**要写清：服务器转发的是端到端加密的内容，看不到明文；服务器会暂时在内存里用到 IP 地址做限流，不写盘、不进日志；推送令牌只存在「用凭据口令加密封好的凭据」里，由手机和电脑持有，服务器不存令牌明文；服务器磁盘上只存作废凭据的随机编号和过期时间。
- [ ] **苹果 App Store 隐私问卷**（App Privacy）：按苹果定义逐项核对「设备 ID」「其他数据」是否算「收集」。我们的做法是不关联到用户、不用于追踪，但请你对照苹果当前页面确认。
- [ ] **推送属于第三方处理**：iOS 经苹果 APNs、安卓经谷歌 FCM，隐私政策里要说一句。推送内容只有固定的一句话和密文信封。
- [ ] **加密合规**：App 用了端到端加密，上架时的「加密出口合规」问卷要如实填；在中国大陆提供服务时是否涉及商用密码相关要求，请向熟悉的人确认。
- [ ] **大陆服务器要备案**；个人开发者能不能备「提供服务」类网站，以备案平台当时的要求为准。
- [ ] **个人信息保护**：因为不收集账号和内容，范围很小，但「IP 地址」在一些地区（如欧盟）属于个人数据，隐私政策里写明用途（限流）和保存方式（只在内存里、不超过几分钟）即可。
- [ ] **滥用和投诉联系方式**：在官网放一个联系邮箱，服务器被滥用时你能快速关停（`docker compose ... stop relay` 即可）。

## 七、正式开放（你点头之后才做）

1. 把 `packages/mobile-client/src/hostedRelay.mjs` 里的 `OFFICIAL_RELAY_URL` 填成 `wss://<中继域名>/ws`，提交。
2. 测一遍：手机设置里出现「官方托管」，选它能连上；手机桥设置里「中继」「推送网关」都有「官方托管」；断网或把官方地址停掉后，局域网直连不受影响。
3. 发手机桥插件 0.19.0 和新版手机 App（这一步按各自的发布流程，需要你同意）。
4. 开放后第一周每天看监控输出，必要时按 OFFICIAL.md 调限额。
5. 在开放说明里写清「先免费」，不要写会员、购买字样。

## 八、之后每个月

- 看监控和证书是否正常（Caddy 自动续期，续期失败会在日志里）。
- 苹果 `.p8` 不会过期，但开发者账号年费到期会让推送失效。
- 轮换 `grant_secret` 的时机和步骤见 OFFICIAL.md。
