use std::{net::Ipv4Addr, sync::Arc};

use app_kernel::Kernel;
use app_system_net::{Lan, LanService, Links, LinksService, Net, Tls};
use fuyu_system_net::{lan::LanV1, links::LinksV1};

pub fn links(kernel: &Kernel, net: &Net, host: Ipv4Addr) -> Result<(), String> {
    let links = Links::new(net.clone(), Tls::new(net.clone(), None), host);
    let lan = Lan::new(net.clone(), host);
    let linking = Arc::new(LinksService(links.clone()));
    let around = Arc::new(LanService(lan.clone()));
    kernel.system(
        "links",
        move |plugin| {
            links.release(plugin);
            lan.release(plugin);
        },
        move |ctx| {
            let (telling, here, discovered) = (
                Arc::clone(&linking),
                Arc::clone(&around),
                Arc::clone(&around),
            );
            ctx.provide::<LinksV1>(linking)
                .own(LinksV1::happened(), move |caller, (), out| {
                    telling.happened(&caller, out)
                });
            ctx.provide::<LanV1>(around)
                .state(LanV1::here(), move |_, (), out| here.here(out))
                .own(LanV1::discovered(), move |caller, browse, out| {
                    discovered.discovered(&caller, browse, out)
                });
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use app_system_base::{place::DataDir, test_dir::TestDir};
    use fuyu_system_base::Caller;
    use fuyu_system_net::links::Listen;

    use super::*;
    use crate::base_tests::kernel;

    #[test]
    fn nothing_is_open_until_a_plugin_asks_and_listening_is_written_down() {
        let dir = TestDir::new("system-all-links");
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let kernel = kernel(&dir, &runtime);
        let root = dir.path().to_owned();
        let folder: DataDir = Arc::new(move |plugin: &str| root.join(plugin));
        let net = crate::net(&kernel, "test", folder, None, None).expect("registered");
        links(&kernel, &net, Ipv4Addr::LOCALHOST).expect("registered");
        let caller = || Caller::of(&Arc::from("@a/phones"));
        assert!(kernel.traces("@a/phones").is_empty());
        let listen = Listen::new().with_path("/ws".into());
        let service = kernel.service::<LinksV1>();
        let open = runtime.block_on(service.listen(caller(), listen));
        let port = open.expect("open").port;
        let traces = kernel.traces("@a/phones");
        let lines: Vec<&str> = traces.iter().map(|trace| trace.what.as_str()).collect();
        assert_eq!(lines, [format!("127.0.0.1:{port}")]);
        runtime
            .block_on(service.unlisten(caller(), ()))
            .expect("closed");
        std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).expect("free again");
    }
}
