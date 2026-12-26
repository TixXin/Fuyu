use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::blob::Blobs;
use app_system_data::db::DataDir;
use app_system_machine::secrets::Secrets;
use app_system_net::{CharsetService, DataFolder, Kept, Net, NetService, SecretSource, SocketsService, Tls, TlsService};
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
    let tls = Tls::new(net.clone(), blobs);
    let lines = Arc::new(TlsService(tls.clone()));
    kernel.system(
        "net",
        move |plugin| {
            released.release(plugin);
            tls.release(plugin);
        },
        move |ctx| {
            ctx.provide::<NetV1>(service)
                .state(NetV1::status(), |_, (), out| app_system_net::watch_status(out));
            ctx.provide::<TlsV1>(lines);
            ctx.provide::<CharsetV1>(Arc::new(CharsetService));
            ctx.provide::<SocketsV1>(Arc::new(SocketsService));
            Ok(())
        },
    )?;
    Ok(net)
}
