use std::{io::Write, process::Child, thread};

pub(super) fn feed(child: &mut Child, text: String) {
    if let Some(mut stdin) = child.stdin.take() {
        thread::spawn(move || {
            let _ = stdin.write_all(text.as_bytes());
        });
    }
}
