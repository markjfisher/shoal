#![forbid(unsafe_code)]
#[cfg(feature = "gui")]
mod feed;
#[cfg(feature = "gui")]
mod graph;
#[cfg(feature = "gui")]
mod gui;
mod model;
mod observe;
#[cfg(feature = "gui")]
mod patch;
#[cfg(feature = "gui")]
mod workspace;

use std::{env, path::Path, process::ExitCode, time::Duration};

fn run() -> Result<(), String> {
    const USAGE: &str =
        "usage: shoal --remote /absolute/socket/path [--watch SECONDS (1..3600) | --gui]";
    let args: Vec<_> = env::args().skip(1).collect();
    let [flag, path, rest @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let path = Path::new(path);
    if flag != "--remote" || !path.is_absolute() {
        return Err(USAGE.into());
    }
    let watch = match rest {
        #[cfg(feature = "gui")]
        [option] if option == "--gui" => return gui::run(path.to_owned()),
        #[cfg(not(feature = "gui"))]
        [option] if option == "--gui" => return Err("rebuild with --features gui for --gui".into()),
        [] => None,
        [option, seconds] if option == "--watch" => {
            let n = seconds.parse().map_err(|_| USAGE)?;
            if !(1..=3600).contains(&n) {
                return Err(USAGE.into());
            }
            Some(Duration::from_secs(n))
        }
        _ => return Err(USAGE.into()),
    };
    observe::run(path, watch).map_err(|e| format!("{}: {e}", path.display()))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("shoal: {e}");
            ExitCode::FAILURE
        }
    }
}
