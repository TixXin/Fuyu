#[path = "board/fake.rs"]
mod samples;
#[path = "first_board/data.rs"]
mod data;
#[path = "first_board/probe.rs"]
mod probe;
#[path = "first_board/scenarios.rs"]
mod scenarios;
#[path = "first_board/shoot.rs"]
mod shoot;

use std::{collections::HashSet, path::PathBuf};

use app_kit::{Assets, Spec, Theme, install};
use gpui::{App, Application};

type Done<T> = Result<T, Box<dyn std::error::Error>>;

struct Config {
    folder: PathBuf,
    shots: Vec<scenarios::Shot>,
    run_probes: bool,
}

fn parse_args(words: &[String]) -> Done<Config> {
    let usage = "Usage: --shoot <folder> [filter ...]";
    if words.len() < 2 {
        return Err(usage.into());
    }
    if words[0] != "--shoot" {
        return Err(format!("unknown argument {:?}; {usage}", words[0]).into());
    }
    let folder = &words[1];
    if folder.is_empty() || folder.starts_with('-') {
        return Err(format!("invalid --shoot folder {:?}; {usage}", folder).into());
    }
    let filters = &words[2..];
    let mut seen = HashSet::new();
    for word in filters {
        if word.starts_with('-') {
            return Err(format!("unexpected option {:?}; {usage}", word).into());
        }
        let clean = word.strip_suffix(".png").unwrap_or(word.as_str());
        if !seen.insert(clean) {
            return Err(format!("duplicate argument {:?}; {usage}", word).into());
        }
    }
    let (shots, run_probes) = scenarios::select(filters)?;
    Ok(Config {
        folder: PathBuf::from(folder),
        shots,
        run_probes,
    })
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let config = match parse_args(&words) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };
    Application::with_platform(gpui_platform::current_platform(false))
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            install(Theme::new(&Spec::default()), cx);
            cx.spawn(async move |cx| {
                let done = async {
                    shoot::all(&config.folder, &config.shots, cx).await?;
                    if config.run_probes {
                        probe::all(cx).await?;
                    }
                    cx.update(|cx| cx.quit());
                    Done::Ok(())
                }
                .await;
                if let Err(error) = done {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}
