use super::{json_offer, plan::PROG_ID, registry::Registry};

const OURS: [&str; 2] = [PROG_ID, json_offer::PROG_ID];
const NEVER_A_DEFAULT: &str = "AllowSilentDefaultTakeOver";
const PROGRAMS_WITHOUT_A_DEFAULT: usize = 2;

fn choice_keys(extension: &str) -> [String; 2] {
    let kept = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{extension}");
    [format!(r"{kept}\UserChoice"), format!(r"{kept}\UserChoiceLatest\ProgId")]
}

fn opens_files(registry: &mut dyn Registry, prog_id: &str) -> bool {
    !prog_id.is_empty() && !registry.class_subkeys(&format!(r"{prog_id}\shell")).is_empty()
}

fn chosen_by_the_user(registry: &mut dyn Registry, extension: &str) -> bool {
    choice_keys(extension).iter().any(|key| {
        registry
            .read_string(key, "ProgId")
            .is_some_and(|prog_id| prog_id.eq_ignore_ascii_case(PROG_ID) || opens_files(registry, &prog_id))
    })
}

fn other_programs(registry: &mut dyn Registry, extension: &str) -> usize {
    let mut listed = registry.class_values(&format!(r".{extension}\OpenWithProgids"));
    listed.extend(registry.class_default(&format!(".{extension}")));
    let mut others: Vec<String> = Vec::new();
    for prog_id in listed {
        let known = OURS.iter().copied().chain(others.iter().map(String::as_str)).any(|name| name.eq_ignore_ascii_case(&prog_id));
        if !known && opens_files(registry, &prog_id) && !registry.class_values(&prog_id).iter().any(|name| name == NEVER_A_DEFAULT) {
            others.push(prog_id);
        }
    }
    others.len()
}

pub fn can_join(registry: &mut dyn Registry, extension: &str) -> bool {
    chosen_by_the_user(registry, extension) || other_programs(registry, extension) >= PROGRAMS_WITHOUT_A_DEFAULT
}
