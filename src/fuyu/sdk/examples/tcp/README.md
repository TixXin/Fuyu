# 直连一个 TCP 设备

示例只定义函数。把用户选的主机名和端口传给它。示例设备的协议很简单，收到 `02 00 FF 03` 后回一段非空字节，再结束发送。示例最多接收 64 KiB，应答为空或过长就报错。需要加密时用 `tls/v1`。

- Rust 插件用 [exchange.rs](exchange.rs)。依赖 `fuyu-plugin`、`fuyu-system-base` 和 `fuyu-system-net`。在处理动作时调用 `exchange(cx, host, port, Act::Received)`，让这个动作接收 `Result<Bytes, Failure>`。
- Node 插件用 [exchange.ts](exchange.ts)。从 `@fuyu-app/plugin` 导入 `TcpV1`。在处理动作时用 `cx.run(exchange(cx, host, port), received, failed)` 把结果交回插件。句柄是 `bigint`，字节是 `Uint8Array`。

在 Rust 插件清单的 `uses` 或 Node 插件的 `fuyu.uses` 里填 `tcp/v1`。旧主程序没有这项服务时，提示用户升级或停用这项功能。不要把句柄存进插件状态。

## 调用约定

1. `open` 直连一个端点，不走代理。域名、IPv4 和 IPv6 都可以，IPv6 可以带方括号。不要传网址。端口为 1 到 65535。建连和每次读都要给 1 到 60000 毫秒的时限。每个插件最多占 16 个名额，包含还在建连的请求。建连成功后 60 秒内要开始首次读写。
2. `write` 每次发 1 字节到 1 MiB。零字节可以出现在帧里，空帧会报 `bad-params`。系统只接收一部分时主程序继续写，总共最多等 30 秒。成功表示系统收下了全部数据。写入中断可能已发出一部分，连接会关闭，别自动重发。
3. `read` 的 `most` 为 1 字节到 256 KiB。读到多少就返回多少，上限以内可能分多次到达。正常结束会单独返回空数据和 `end = true`，同时收回句柄。连接重置等异常报 `gone`。等不到数据报 `timeout`，可以继续读。每条连接可同时读和写，同方向的并发请求报 `busy`。
4. `close` 可以重复调用，正在等待的操作会收到 `gone`。不能读写或关闭其他插件的连接。插件这次运行结束时，主程序也会关闭它的全部连接。

地址或参数越界报 `bad-params`。域名解析失败报 `no-host`，对端拒接报 `refused`，网络不可达报 `unreachable`。断开后不会自动重连。

Rust 丢弃等待中的调用、Node 触发传入的 `AbortSignal` 都会请求取消。建连中取消会释放名额。等待读取时取消不消费缓冲里的数据。调用已完成后再取消无法撤回已经交出的字节。拿到句柄后，无论成功还是出错都要关闭，关闭时不要复用已取消的信号。
