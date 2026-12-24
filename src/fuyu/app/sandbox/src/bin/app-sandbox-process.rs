use std::{io, path::Path};

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [word, path] = args.as_slice() else {
        return app_sandbox::serve();
    };
    if word != "replay" {
        return app_sandbox::serve();
    }
    let replayed = app_sandbox::replay(Path::new(path)).map_err(io::Error::other)?;
    for (batch, answer) in &replayed.turns {
        println!("> {}", String::from_utf8_lossy(batch));
        println!("< {}", String::from_utf8_lossy(answer));
    }
    for line in &replayed.lines {
        println!("{line}");
    }
    println!(
        "recorded: {}",
        replayed.was.as_deref().unwrap_or("no fault")
    );
    println!(
        "replayed: {}",
        replayed.now.as_deref().unwrap_or("no fault")
    );
    Ok(())
}
