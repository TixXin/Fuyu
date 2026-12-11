# 团队源

团队源让一个团队（公司、社群）分发自己的插件，不经过官方市场，同时仍然能验证来源：用户在设置里填入团队的**公钥**，浮屿只信这把公钥签名的索引。适合内部工具、还没打算公开的插件。

团队源里的插件**不经过浮屿官方审核**，浮屿一律按「未审核」处理：安装前照样逐项确认权限，不进一键安装，不享受官方市场的推荐、统计和官方标记。官方市场的行为一点没变：没加团队源时什么都不会出现。

## 用户怎么加

设置 → 插件页右上角「更多操作」→「团队源…」→「添加团队源…」：

1. 填名称、索引地址（`https`）、索引公钥；要用团队自己的撤销名单就把撤销名单地址和它的公钥也填上（两项一起填）。公钥向团队管理员要，**不要从陌生人发来的链接里取**。
2. 浮屿显示这把公钥的指纹，**用另一个渠道向管理员核对一致**，勾上「我已核对」才能添加。浮屿不静默预置、不从网页一键添加、不下发源。
3. 添加时马上拉一次索引：签名对不上、内容不合格就**不添加**；只是连不上网则先加上，状态显示「出错」，之后刷新。

规则：

- 地址只收 `https`（`http`、带用户名密码、带查询串的都拒绝）。要用内网地址，也需要 `https`。
- 最多 8 个团队源。同一把公钥不能出现在两个源里，也不能和官方的公钥相同；索引公钥和撤销名单公钥必须是两把。
- 名称不能自称「官方」（含 `official`、`官方`）。
- 团队源只管插件：**不能**提供浮屿本体的更新，也不提供动作和套装（这两项只认官方索引）。

## 团队怎么做一个源

团队源的索引格式和官方的**一模一样**（格式见[市场规则](market-rules.md)和[发布](publish.md)里的 `index.v3.json`、`revoked.v3.json`），分别和一个 `.sig` 文件放在同一个 `https` 目录下：

```text
https://plugins.example.com/index.v3.json
https://plugins.example.com/index.v3.json.sig
https://plugins.example.com/revoked.v3.json        可选
https://plugins.example.com/revoked.v3.json.sig
```

和官方索引不同的地方：

- 所有插件的 `publisher.official` 必须是 `false`，也不能有 `curation.tier: "official"`：带了官方标记的索引**整份被拒绝**。`curation` 和 `stats` 的其他内容浮屿会忽略。
- 插件名和官方撞了不行：`@fuyu/*` 和官方索引里已有的名字，浮屿在客户端直接忽略那一条，并在源的详情里列出来。官方以后上架了同名插件，团队源那一条同样会被忽略。
- 第三方插件照旧要作者签名（`authorKeys` 和每个版本的 `authorSignature`），作者密钥由团队自己维护；`repository` 仍然是 `https://github.com/<所有者>/<仓库>`，所有者要和名字的作用域一致。
- 索引 7 天过期（按 `generatedAt` 和 `expires` 的较早者），撤销名单 90 天；到期没重签，这个源的插件会从列表里消失、已装的不再更新。要定期重签。

### 密钥和签名

各生成一把索引密钥和一把撤销名单密钥（Ed25519，PKCS8 PEM）。私钥放在你自己的机器上或 CI 的密文里，不要进仓库；不要用你的作者签名密钥。`fuyu-plugin keygen` 在 Windows 上存的是系统加密过的文件，下面的脚本读不了，所以团队源的密钥用这段单独生成：

```js
import { createHash, createPublicKey, generateKeyPairSync } from "node:crypto";
import { writeFileSync } from "node:fs";

const { privateKey } = generateKeyPairSync("ed25519");
writeFileSync(process.argv[2], privateKey.export({ format: "pem", type: "pkcs8" }), { mode: 0o600 });
const raw = createPublicKey(privateKey).export({ format: "der", type: "spki" }).subarray(-32);
console.log({ keyId: createHash("sha256").update(raw).digest("hex").slice(0, 16), publicKey: raw.toString("base64") });
```

把打印出的 `publicKey` 发给用户。签名是对文件内容的 Ed25519 签名（换行先统一成 `\n`），`.sig` 文件是 `{ "keyId", "signature" }`：

```js
import { createHash, createPrivateKey, createPublicKey, sign } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";

const [file, keyFile] = process.argv.slice(2);
const privateKey = createPrivateKey(readFileSync(keyFile, "utf8"));
const raw = createPublicKey(privateKey).export({ format: "der", type: "spki" }).subarray(-32);
const text = readFileSync(file, "utf8").replaceAll("\r\n", "\n");
const signature = sign(null, Buffer.from(text, "utf8"), privateKey).toString("base64");
const keyId = createHash("sha256").update(raw).digest("hex").slice(0, 16);
writeFileSync(`${file}.sig`, `${JSON.stringify({ keyId, signature }, null, 2)}\n`);
```

`keyId` 是公钥原始 32 字节的 SHA-256 前 16 个十六进制字符；浮屿给用户看的指纹就是它，每 4 位一组。

## 浮屿怎么对待团队源

| 情况 | 行为 |
|---|---|
| 列表 | 市场里团队源的插件带「团队源 · 名称」标签；安装确认第一行写「来自「名称」团队源，非浮屿官方审核」 |
| 同名包来自两个团队源 | 都不自动选：两边都从列表里隐藏，源详情里写明冲突；API `installMarket({ name, source })` 可以明确指定 |
| 装好之后 | 这个插件**钉在**装它的源上（记在 `market-state.json` 的 `pluginSources`）：只从同一个源更新；别的源（包括官方）想提供同名版本，列表里标「装自……，不在这里更新」，不提供安装和更新。要换源就先卸载再装，卸载时清除钉住 |
| 索引验签不过、内容不合格 | 整个源不加载，缓存删掉，插件从列表里消失；已装的插件不卸载，但暂停自动更新 |
| 收到更旧的索引（序号回退） | 拒绝，继续用原来验过的那份，状态显示「出错」 |
| 撤销名单 | 每个源自己的名单、自己的序号。只对**从这个源装的**插件生效（可以停用它们）；点名官方或别的来源插件的条目一律忽略 |
| 移除源 | 缓存和列表删掉；已装的插件保留并继续运行，不再更新，钉住保留，设置里显示「来源已移除」 |
| 下载 | 团队源的索引、图标、插件包都**直连**，不走 GitHub 镜像；包按索引里的 SHA-256 校验 |

用户怎么处理异常：状态显示「出错」时在团队源面板里点「刷新」看原因；不再信任某个团队就「移除」，再把它装过的插件逐个卸载或换来源。
