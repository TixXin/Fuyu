use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::blob::Blobs;
use app_system_data::db::DataDir;
use app_system_machine::secrets::Secrets;
use app_system_net::TcpService;
use app_system_net::{CharsetService, DataFolder, Kept, Net, NetService, SecretSource, SocketsService, Tls, TlsService};
use fuyu_system_net::tcp::TcpV1;
use fuyu_system_net::{charset::CharsetV1, net::NetV1, sockets::SocketsV1, tls::TlsV1};

use crate::trace::tracer;

pub fn net(
    kernel: &Kernel,
    agent: &str,
    data_dir: DataDir,
    blobs: Option<Blobs>,
    secrets: Option<Secrets>,
) -> Result<Net, String> {
    let secrets = secrets.map(|secrets| -> SecretSource {
        Arc::new(move |plugin: &str, name: &str| secrets.get(plugin, None, name))
    });
    let kept = Kept {
        files: DataFolder(data_dir),
        blobs: blobs.clone(),
        secrets,
    };
    let net = Net::new(agent, Arc::new(kept), tracer(kernel));
    let service = Arc::new(NetService(net.clone()));
    let released = net.clone();
    let tcp = Arc::new(TcpService::new(net.clone()));
    let tcp_release = Arc::clone(&tcp);
    let tls = Tls::new(net.clone(), blobs);
    let lines = Arc::new(TlsService(tls.clone()));
    kernel.system(
        "net",
        move |plugin| {
            released.release(plugin);
            tcp_release.release(plugin);
            tls.release(plugin);
        },
        move |ctx| {
            ctx.provide::<NetV1>(service)
                .state(NetV1::status(), |_, (), out| app_system_net::watch_status(out));
            ctx.provide::<TlsV1>(lines);
            ctx.provide::<TcpV1>(tcp.clone());
            ctx.run_ended(move |plugin| tcp.release(plugin));
            ctx.provide::<CharsetV1>(Arc::new(CharsetService));
            ctx.provide::<SocketsV1>(Arc::new(SocketsService));
            Ok(())
        },
    )?;
    Ok(net)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use app_system_base::test_dir::TestDir;
    use fuyu_system_base::{Caller, Failure};
    use fuyu_system_net::tcp::Read;

    use super::*;

    #[test]
    fn the_kernel_routes_both_wire_and_typed_tcp_calls() {
        let dir = TestDir::new("system-all-tcp");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let kernel = crate::base_tests::kernel(&dir, &runtime);
        let folder = dir.path().to_owned();
        let data: DataDir = Arc::new(move |owner| folder.join(owner));
        net(&kernel, "test", data, None, None).unwrap();
        let invalid = br#"{"host":"device","port":0,"timeoutMs":1000}"#.to_vec();
        let call = kernel.call("tcp/v1", "open", invalid, Duration::from_secs(5));
        assert!(runtime.block_on(call).unwrap_err().is(Failure::BAD_PARAMS));
        let tcp = kernel.service::<TcpV1>();
        let read = tcp.read(Caller::of(&Arc::from("a")), Read::new(1, 1, 1000));
        assert!(runtime.block_on(read).unwrap_err().is("gone"));
    }
}
