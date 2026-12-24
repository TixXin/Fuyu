use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::blob::Blobs;
use app_system_data::db::DataDir;
use app_system_machine::secrets::Secrets;
use app_system_net::{DataFolder, Kept, Net, NetService, SecretSource};
use fuyu_system_net::net::NetV1;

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
        blobs,
        secrets,
    };
    let net = Net::new(agent, Arc::new(kept), tracer(kernel));
    let service = Arc::new(NetService(net.clone()));
    let released = net.clone();
    kernel.system(
        "net",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.provide::<NetV1>(service);
            Ok(())
        },
    )?;
    Ok(net)
}
