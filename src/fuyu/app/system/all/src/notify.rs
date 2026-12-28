use std::sync::Arc;

use app_kernel::{Kernel, KernelRef};
use app_system_base::{main_thread::MainThread, reply::owner};
use app_system_integration::appearance::AppearanceService;
use app_system_integration::notify::{Notifications, NotifyService, Plugins};
use fuyu_system_integration::{appearance::AppearanceV1, notify::NotifyV1};

use crate::trace::tracer;

struct Installed(KernelRef);

impl Plugins for Installed {
    fn installation(&self, plugin: &str) -> Option<String> {
        let found = self.0.upgrade()?.plugins().into_iter();
        let mut found = found.filter(|one| &*one.id == plugin);
        let one = found.next()?;
        Some(format!("{} {}", one.since, one.folder.display()))
    }

    fn name(&self, plugin: &str) -> Option<String> {
        let kernel = self.0.upgrade()?;
        let locale = kernel.locale();
        let one = kernel.plugins().into_iter().find(|one| &*one.id == plugin)?;
        Some(one.manifest?.title.get(&locale).to_owned())
    }

    fn locale(&self) -> String {
        self.0.upgrade().map_or_else(String::new, |kernel| kernel.locale())
    }
}

pub fn notify(kernel: &Kernel, main: MainThread) -> Result<(), String> {
    let looks = Arc::new(AppearanceService::new(main.clone()));
    let installed = Arc::new(Installed(kernel.downgrade()));
    let notifications = Arc::new(Notifications::system(main, tracer(kernel), installed));
    let released = Arc::clone(&notifications);
    kernel.system(
        "notify",
        move |plugin| released.release(plugin),
        move |ctx| {
            let (others, badges) = (Arc::clone(&notifications), Arc::clone(&notifications));
            let pressed = Arc::clone(&notifications);
            ctx.provide::<NotifyV1>(Arc::new(NotifyService(notifications)))
                .own(NotifyV1::pressed(), move |caller, (), out| {
                    pressed.watch_pressed(owner(&caller), out)
                })
                .by_user()
                .own(NotifyV1::others(), move |caller, wanted, out| {
                    others.watch_others(owner(&caller), wanted, out)
                })
                .state(NotifyV1::badges(), move |_, icons, out| {
                    badges.watch_badges(icons, out)
                });
            Ok(())
        },
    )?;
    kernel.system(
        "appearance",
        |_| {},
        move |ctx| {
            ctx.provide::<AppearanceV1>(looks.clone())
                .state(AppearanceV1::changed(), move |_, (), out| looks.watch(out));
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use app_system_base::test_dir::TestDir;
    use fuyu_system_base::Caller;

    use super::*;

    #[test]
    fn it_registers_once_and_nobody_but_the_user_makes_it_ask() {
        let dir = TestDir::new("system-all-notify");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_time()
            .build()
            .expect("a runtime");
        let kernel = crate::base_tests::kernel(&dir, &runtime);
        let main: MainThread = Arc::new(|_| panic!("the user was asked"));
        assert_eq!(notify(&kernel, Arc::clone(&main)), Ok(()));
        let again = notify(&kernel, main).expect_err("registered twice");
        assert!(again.ends_with("is already there"), "{again}");
        let service = kernel.service::<NotifyV1>();
        let plugin = Caller::of(&Arc::from("@a/b"));
        let asked = runtime.block_on(service.ask(plugin, ()));
        assert!(asked.is_err_and(|failure| failure.is("unsupported")));
    }
}
