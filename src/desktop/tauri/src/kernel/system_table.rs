use std::sync::OnceLock;

use fuyu_kernel::commands::CommandTable;
use serde_json::Value;

static TABLE: OnceLock<CommandTable> = OnceLock::new();

fn table() -> &'static CommandTable {
    TABLE.get_or_init(|| {
        let mut table = CommandTable::new();
        let registered = fuyu_kernel::system_widgets::commands::register(&mut table)
            .and_then(|()| fuyu_kernel::system_levels::commands::register(&mut table))
            .and_then(|()| fuyu_kernel::bluetooth_access::register(&mut table))
            .and_then(|()| fuyu_kernel::device_events::register(&mut table));
        if let Err(error) = registered {
            eprintln!("[kernel] {error}");
        }
        table
    })
}

pub(crate) fn call(name: &str) -> Value {
    table().call(name, Value::Null).unwrap_or(Value::Null)
}
