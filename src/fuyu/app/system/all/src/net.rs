use std::sync::Arc;

use app_kernel::Kernel;
use app_system_data::db::DataDir;
use app_system_net::{DataFolder, Net, NetService};
use fuyu_system_net::net::NetV1;

use crate::trace::tracer;

pub fn net(kernel: &Kernel, agent: &str, data_dir: DataDir) -> Result<Net, String> {
    let net = Net::new(agent, Arc::new(DataFolder(data_dir)), tracer(kernel));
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
