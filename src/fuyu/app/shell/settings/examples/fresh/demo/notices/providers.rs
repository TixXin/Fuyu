use std::{fs, path::Path, sync::Arc};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Refusal, Runner, Status};
use app_shell_settings::Desk;
use fuyu_api::PluginRuntime::{self, Node, Rust};
use tokio::runtime::{Builder, Runtime};

pub(super) const PINE: &str = "@pine/timer";
pub(super) const CALENDAR: &str = "@demo/calendar";

const TIMER: &str = r#"
title = { zh = "计时器", en = "Timer" }
[[points]]
kind = "island.banner/v2"
id = "end"
title = { zh = "倒计时结束", en = "Countdown finished" }
"#;

const EVENTS: &str = r#"
title = { zh = "日历", en = "Calendar" }
[[points]]
kind = "island.banner/v2"
id = "start"
title = { zh = "日程开始", en = "Event starting" }
[[points]]
kind = "island.banner/v2"
id = "invite"
title = { zh = "新邀请", en = "New invitation" }
"#;

struct NoExecution;

impl Runner for NoExecution {
    fn available(&self, runtime: PluginRuntime) -> bool {
        app_kernel::supports_runtime(runtime)
    }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async { Err(Refusal::Failed("通知示例不运行插件".into())) })
    }
}

pub(super) fn attach(desk: &Desk, home: &Path, empty: bool) -> Result<Runtime, Box<dyn std::error::Error>> {
    let runtime = Builder::new_current_thread().enable_time().build()?;
    let kernel = Kernel::new(Options {
        home: home.join("engine"),
        runner: Arc::new(NoExecution),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: runtime.handle().clone(),
    });
    if !empty {
        for (id, kind, points) in [("@lake/timer", Rust, TIMER), (PINE, Node, TIMER), (CALENDAR, Rust, EVENTS)] {
            let folder = home.join("samples").join(id);
            fs::create_dir_all(&folder)?;
            let entry = match kind {
                Rust => "plugin.wasm",
                Node => "plugin.mjs",
            };
            fs::write(folder.join(entry), [])?;
            let manifest = format!(r#"
id = "{id}"
runtime = "{}"
version = "1.0"
license = "MIT"
icon = "bell"
summary = {{ zh = "", en = "" }}
start_if = "setting:folder"
settings = [{{ key = "folder", kind = "folder", title = {{ zh = "目录", en = "Folder" }}, default = "" }}]
{points}"#, kind.as_str());
            fs::write(folder.join("plugin.toml"), manifest)?;
            runtime.block_on(kernel.install(folder, false, Patience::User))?;
            if kernel.status(id) != Some(Status::NotNeeded) {
                return Err(format!("通知示例插件状态异常 {id}").into());
            }
        }
    }
    desk.ready(Arc::new(kernel));
    Ok(runtime)
}
