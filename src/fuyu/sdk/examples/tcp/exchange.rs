use fuyu_plugin::{Cx, Failure, Movable};
use fuyu_system_base::{Bytes, Caller};
use fuyu_system_net::tcp::{Close, Open, Read, Tcp, TcpV1, Write};

pub fn exchange<A: Movable + 'static>(
    cx: &mut Cx<'_, A>,
    host: String,
    port: u16,
    done: impl FnOnce(Result<Bytes, Failure>) -> A + Movable + 'static,
) {
    let tcp = cx.client::<TcpV1>();
    cx.run(async move {
        let caller = Caller::default;
        let id = tcp.open(caller(), Open::new(host, port, 5_000)).await?.id;
        let result = async {
            let frame = Bytes(vec![0x02, 0x00, 0xff, 0x03]);
            tcp.write(caller(), Write::new(id, frame)).await?;
            let mut reply = Vec::new();
            loop {
                let part = tcp.read(caller(), Read::new(id, 4096, 5_000)).await?;
                if part.end {
                    if reply.is_empty() {
                        return Err(Failure::new(Failure::BAD_RESULT, "设备没有应答"));
                    }
                    return Ok(Bytes(reply));
                }
                if reply.len() + part.data.0.len() > 64 * 1024 {
                    return Err(Failure::new(Failure::TOO_LARGE, "设备应答超过 64 KiB"));
                }
                reply.extend(part.data.0);
            }
        }.await;
        let closed = tcp.close(caller(), Close::new(id)).await;
        let reply = result?;
        closed?;
        Ok(reply)
    }, done);
}
