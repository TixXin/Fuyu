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
    let tls_ended = tls.clone();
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
            ctx.run_ended(move |plugin| {
                tcp.release(plugin);
                tls_ended.release(plugin);
            });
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

    #[test]
    fn tls_connections_are_released_when_a_plugin_run_ends() {
        use std::net::TcpListener;
        use std::sync::mpsc;

        use fuyu_system_net::tls::Connect;

        use crate::base_tests::{QuietRunner, install_quiet, kernel_with};

        let dir = TestDir::new("system-all-tls-run-ended");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .unwrap();
        let runner = Arc::new(QuietRunner::default());
        let kernel = kernel_with(&dir, &runtime, runner.clone());
        let folder = dir.path().join("data");
        let data_dir: DataDir = Arc::new(move |owner| folder.join(owner));
        net(&kernel, "test", data_dir, None, None).unwrap();
        install_quiet(&dir, &runtime, &kernel, "@a/mail");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (seen, waited) = mpsc::channel();
        let (done, keep) = mpsc::channel::<()>();
        let accept = std::thread::spawn(move || {
            let (_stream, _) = listener.accept().unwrap();
            let _ = seen.send(());
            let _ = keep.recv_timeout(Duration::from_secs(10));
        });

        let tls = kernel.service::<TlsV1>();
        let connect = Connect::new()
            .with_host("127.0.0.1".into())
            .with_port(port)
            .with_timeout_ms(30_000);
        let task = runtime.spawn(async move {
            tls.connect(Caller::of(&Arc::from("@a/mail")), connect).await
        });
        waited.recv_timeout(Duration::from_secs(5)).unwrap();

        runner.lose_process();
        let failure = runtime
            .block_on(tokio::time::timeout(Duration::from_secs(5), task))
            .expect("tls connect was not cancelled on run_ended")
            .unwrap()
            .unwrap_err();
        assert!(failure.is("gone"), "{failure:?}");
        let _ = done.send(());
        let _ = accept.join();
    }
}
