use fuyu_contracts_island as island;
use fuyu_contracts_plugins::commands;
use fuyu_plugin::api::service;
use fuyu_system_base::timer;
use fuyu_system_data::{db, text};
use fuyu_system_desktop::apps;
use fuyu_system_integration::shell;

service! {
    pub trait Apps as AppsV1 = "apps/v1" {
        async fn installed(()) -> Vec<apps::Installed>;
        async fn launch(apps::Launch) -> ();
        event changed -> ();
    }
}

service! {
    pub trait Commands as CommandsV1 = "commands/v1" {
        async fn list(()) -> Vec<commands::Command>, items;
        async fn plugins(()) -> Vec<commands::Plugin>, items;
        async fn run(commands::Run) -> ();
        event changed -> ();
    }
}

service! {
    pub trait Text as TextV1 = "text/v1" {
        async fn pinyin(text::Texts) -> Vec<text::Spelling>;
    }
}

service! {
    pub trait Db as DbV1 = "db/v1" {
        async fn open(db::Open) -> db::Opened;
        async fn transaction(db::Transaction) -> Vec<db::Changes>;
        stream fn query(db::Query) -> db::Page;
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn wait(timer::Wait) -> (), within 3600;
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(island::Open) -> ();
        async fn close(()) -> ();
    }
}

service! {
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        async fn open(shell::Open) -> ();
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
        part_of::<super::AppsV1, super::apps::AppsV1>();
        part_of::<super::CommandsV1, super::commands::CommandsV1>();
        part_of::<super::TextV1, super::text::TextV1>();
        part_of::<super::DbV1, super::db::DbV1>();
        part_of::<super::TimerV1, super::timer::TimerV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
        part_of::<super::ShellIntegrationV1, super::shell::ShellIntegrationV1>();
    }
}
