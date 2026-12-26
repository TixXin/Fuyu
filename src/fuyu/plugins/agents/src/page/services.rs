use fuyu_contracts_island as island;
use fuyu_plugin::api::service;
use fuyu_system_input::clipboard;
use fuyu_system_integration::shell;

service! {
    pub trait Clipboard as ClipboardV1 = "clipboard/v1" {
        async fn write(clipboard::Write) -> ();
    }
}

service! {
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        async fn reveal(shell::Reveal) -> ();
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(island::Open) -> ();
    }
}

#[cfg(test)]
mod tests {
    use fuyu_plugin::api::Contract;

    fn part_of<Slim: Contract, Whole: Contract>() {
        assert_eq!(Slim::NAME, Whole::NAME);
        assert!(Slim::METHODS.iter().all(|method| Whole::METHODS.contains(method)));
    }

    #[test]
    fn every_method_listed_here_is_in_the_contract() {
        part_of::<super::ClipboardV1, super::clipboard::ClipboardV1>();
        part_of::<super::ShellIntegrationV1, super::shell::ShellIntegrationV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
    }
}
