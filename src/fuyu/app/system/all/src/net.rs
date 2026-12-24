use std::sync::Arc;

use app_kernel::Kernel;
use app_system_data::db::DataDir;
use app_system_net::{DataFolder, Local, Net, NetService, Reach};
use fuyu_system_net::net::NetV1;

use crate::trace::tracer;

pub fn net(kernel: &Kernel, agent: &str, data_dir: DataDir) -> Result<Net, String> {
    let net = Net::new(agent, Arc::new(DataFolder(data_dir)), tracer(kernel));
    let grants = kernel.grants();
    let (hosts, allows, ports) = (grants.clone(), grants.clone(), grants);
    net.set_reach(Reach {
        hosts: Some(Arc::new(move |plugin| hosts.hosts(plugin))),
        local: Some(Local {
            allows: Arc::new(move |plugin| allows.local_network(plugin)),
            own_ports: Arc::new(move || ports.own_ports()),
        }),
    });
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
