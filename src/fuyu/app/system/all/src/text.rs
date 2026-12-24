use std::sync::Arc;

use app_kernel::Kernel;
use app_system_data::text::TextService;
use fuyu_system_data::text::TextV1;

pub fn text(kernel: &Kernel) -> Result<(), String> {
    kernel.system(
        "text",
        |_| {},
        |ctx| {
            ctx.provide::<TextV1>(Arc::new(TextService));
            Ok(())
        },
    )
}
