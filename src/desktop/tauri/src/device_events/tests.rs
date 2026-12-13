#[test]
fn the_watcher_is_the_background_listed_for_device_events() {
    let catalog = crate::plugin_kernel::builtins::catalog();
    let plugin = catalog.iter().find(|plugin| plugin.id == super::PLUGIN_ID).expect("device-events is a built-in plugin");
    assert_eq!(plugin.background.as_deref(), Some(&[super::WATCHER.to_owned()][..]));
}

#[test]
fn poll_intervals_slow_down_when_collapsed_and_restore_when_active() {
    use std::time::Duration;

    use super::{poll_intervals, PollIntervals};
    use crate::system::power_mode::{PowerMode, PowerRuntimeState};

    let normal = PollIntervals {
        output: Duration::from_secs(1),
        power: Duration::from_secs(2),
        peripheral: Duration::from_secs(15),
        battery: Duration::from_secs(60),
    };
    assert_eq!(poll_intervals(PowerRuntimeState { mode: PowerMode::Normal, active: false }), normal);
    assert_eq!(poll_intervals(PowerRuntimeState { mode: PowerMode::Smart, active: true }), normal);
    assert_eq!(
        poll_intervals(PowerRuntimeState { mode: PowerMode::Smart, active: false }),
        PollIntervals {
            output: Duration::from_secs(2),
            power: Duration::from_secs(4),
            peripheral: Duration::from_secs(45),
            battery: Duration::from_secs(180),
        }
    );
    assert_eq!(
        poll_intervals(PowerRuntimeState { mode: PowerMode::Saver, active: true }),
        PollIntervals {
            output: Duration::from_secs(2),
            power: Duration::from_secs(4),
            peripheral: Duration::from_secs(30),
            battery: Duration::from_secs(120),
        }
    );
    assert_eq!(
        poll_intervals(PowerRuntimeState { mode: PowerMode::Saver, active: false }),
        PollIntervals {
            output: Duration::from_secs(3),
            power: Duration::from_secs(6),
            peripheral: Duration::from_secs(90),
            battery: Duration::from_secs(300),
        }
    );
}
