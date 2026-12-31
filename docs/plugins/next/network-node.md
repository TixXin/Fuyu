# 联网

`net/v1` 会自动用系统的代理和证书。回来的内容分段送到，自己拼起来：

```ts
import { NetV1, type Context } from '@fuyu-app/plugin'

async function load(cx: Context<Act>, url: string) {
  let status = 0
  let body = ''
  await cx.service(NetV1).request({ url, receive: 'text', totalTimeoutMs: 15000 }, {
    signal: cx.signal,
    onPart: part => {
      if (part.type === 'head') status = part.status
      if (part.type === 'text') body += part.text
    }
  })
  if (status < 200 || status > 299) throw new Error(`HTTP ${status}`)
  return JSON.parse(body)
}

cx.run(load(cx, 'https://example.org/data.json'), data => ({ data }), error => ({ failed: String(error) }))
```

- 404、500 不算调用失败，要自己看 `status`。连不上才会抛错。
- `method` 不写就是 `GET`。请求体写 `body: [{ type: 'text', text }]`。
- 要带密钥时，把密钥存进 `secrets/v1`，用 `secretHeaders` 让浮屿填进请求头，插件代码里不出现明文。
- 下载大文件用 `download`，直接写进磁盘，不经过插件。
