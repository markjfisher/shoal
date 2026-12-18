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
mod session;
#[cfg(feature = "gui")]
mod workspace;

use std::{env, path::Path, process::ExitCode, time::Duration};

fn run() -> Result<(), String> {
    const USAGE: &str = "usage: shoal --remote /absolute/socket/path [--watch SECONDS (1..3600)]\nwith gui feature: --remote PATH --gui [--session NAME] | --remote PATH --dry-run FILE | --validate FILE | --import FILE NAME | --export NAME FILE";
    let args: Vec<_> = env::args().skip(1).collect();
    #[cfg(feature = "gui")]
    match args.as_slice() {
        [op, file] if op == "--validate" => {
            let s = session::store::load(Path::new(file))?;
            println!(
                "Valid schema {} · {} · revision {} · {} nodes, {} routes, {} bookmarks",
                s.schema,
                s.uuid,
                s.revision,
                s.nodes.len(),
                s.routes.len(),
                s.bookmarks.len()
            );
            return Ok(());
        }
        [op, file, name] if op == "--import" => {
            return session::store::import(Path::new(file), name);
        }
        [op, name, file] if op == "--export" => {
            let s = session::store::load(&session::store::session_path(name)?)?;
            session::store::export(&s, Path::new(file))?;
            return Ok(());
        }
        _ => {}
    }
    let [flag, path, rest @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let path = Path::new(path);
    if flag != "--remote" || !path.is_absolute() {
        return Err(USAGE.into());
    }
    let watch = match rest {
        #[cfg(feature = "gui")]
        [option, file] if option == "--dry-run" => {
            return session::dry_run(path, session::store::load(Path::new(file))?)
                .map_err(|e| e.to_string());
        }
        #[cfg(feature = "gui")]
        [option] if option == "--gui" => return gui::run(path.to_owned(), None),
        #[cfg(feature = "gui")]
        [gui, opt, name] if gui == "--gui" && opt == "--session" => {
            return gui::run(path.to_owned(), Some(name.clone()));
        }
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
