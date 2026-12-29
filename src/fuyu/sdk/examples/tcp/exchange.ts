import { TcpV1, type Context } from '@fuyu-app/plugin'

export async function exchange<A>(
  cx: Context<A>,
  host: string,
  port: number,
  signal: AbortSignal = cx.signal
): Promise<Uint8Array> {
  const tcp = cx.service(TcpV1)
  const { id } = await tcp.open({ host, port, timeoutMs: 5_000 }, { signal })
  try {
    const frame = new Uint8Array([0x02, 0x00, 0xff, 0x03])
    await tcp.write({ id, data: frame }, { signal })
    const reply = new Uint8Array(64 * 1024)
    let used = 0
    for (;;) {
      const { data, end } = await tcp.read({ id, most: 4096, timeoutMs: 5_000 }, { signal })
      if (end) {
        if (!used) throw new Error('设备没有应答')
        return reply.slice(0, used)
      }
      if (used + data.length > reply.length) throw new Error('设备应答超过 64 KiB')
      reply.set(data, used)
      used += data.length
    }
  } finally {
    await tcp.close({ id })
  }
}
