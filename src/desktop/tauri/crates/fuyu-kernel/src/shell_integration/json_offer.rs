use super::registry::Registry;

pub const PROG_ID: &str = "Fuyu.ActionFile";
pub const PROG_ID_KEY: &str = r"Software\Classes\Fuyu.ActionFile";
pub const OFFER_KEY: &str = r"Software\Classes\.json\OpenWithProgids";
pub const CHOICE_KEYS: [&str; 2] = [
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.json\UserChoice",
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.json\UserChoiceLatest\ProgId",
];

fn chosen_by_the_user(registry: &mut dyn Registry) -> bool {
    CHOICE_KEYS
        .iter()
        .any(|key| registry.read_string(key, "ProgId").is_some_and(|chosen| chosen.eq_ignore_ascii_case(PROG_ID)))
}

pub fn withdraw(registry: &mut dyn Registry) -> Result<bool, String> {
    let offered = registry.read_string(OFFER_KEY, PROG_ID).is_some();
    if offered {
        registry.delete_value(OFFER_KEY, PROG_ID)?;
    }
    let unused = registry.read_string(PROG_ID_KEY, "").is_some() && !chosen_by_the_user(registry);
    if unused {
        registry.delete_tree(PROG_ID_KEY)?;
    }
    Ok(offered || unused)
}

pub fn remove(registry: &mut dyn Registry) -> Result<(), String> {
    let offer = registry.delete_value(OFFER_KEY, PROG_ID);
    registry.delete_tree(PROG_ID_KEY).and(offer)
}
