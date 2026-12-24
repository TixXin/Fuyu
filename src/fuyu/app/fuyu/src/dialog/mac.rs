use std::process::Command;

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

fn show(script: &str) -> bool {
    Command::new("/usr/bin/osascript").args(["-e", script]).output().is_ok_and(|said| said.status.success())
}

pub fn ask(title: &str, text: &str) -> bool {
    show(&format!("display dialog {} with title {} with icon caution", quoted(text), quoted(title)))
}

pub fn tell(title: &str, text: &str) {
    show(&format!("display dialog {} with title {} buttons {{\"OK\"}} default button 1 with icon caution", quoted(text), quoted(title)));
}
