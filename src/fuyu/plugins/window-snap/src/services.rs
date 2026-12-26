use fuyu_plugin::api::service;
use fuyu_system_base::timer;
use fuyu_system_capture::screen;
use fuyu_system_desktop::windows;

service! {
    pub trait Windows as WindowsV1 = "windows/v1" {
        async fn list(()) -> Vec<windows::Window>;
        async fn front(()) -> Option<windows::Window>;
        async fn place(windows::Place) -> windows::Bounds;
    }
}

service! {
    pub trait Screen as ScreenV1 = "screen/v1" {
        async fn displays(()) -> screen::Displays;
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn wait(timer::Wait) -> (), within 3600;
    }
}

#[cfg(test)]
mod tests {
    use fuyu_plugin::api::Contract;

    fn part_of<Slim: Contract, Whole: Contract>() {
        assert_eq!(Slim::NAME, Whole::NAME);
        for method in Slim::METHODS {
            assert!(Whole::METHODS.contains(method), "{} has no method {method}", Whole::NAME);
            let waits = |all: &[(&str, u32)]| all.iter().find(|(name, _)| name == method).map(|(_, secs)| *secs);
            assert_eq!(waits(Slim::WITHIN), waits(Whole::WITHIN), "{} {method}", Whole::NAME);
        }
        for event in Slim::EVENTS {
            assert!(Whole::EVENTS.contains(event), "{} has no event {event}", Whole::NAME);
        }
    }

    #[test]
    fn every_method_listed_here_is_in_the_contract() {
        part_of::<super::WindowsV1, super::windows::WindowsV1>();
        part_of::<super::ScreenV1, super::screen::ScreenV1>();
        part_of::<super::TimerV1, super::timer::TimerV1>();
    }
}
