#![forbid(unsafe_code)]
#[cfg(any(feature = "gui", feature = "service"))]
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
mod feed;
#[cfg(any(feature = "gui", feature = "service"))]
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
mod graph;
#[cfg(feature = "gui")]
mod gui;
mod model;
mod observe;
#[cfg(any(feature = "gui", feature = "service"))]
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
mod patch;
#[cfg(any(feature = "gui", feature = "service"))]
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
mod session;
#[cfg(any(feature = "gui", feature = "service"))]
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
mod workspace;

#[cfg(feature = "service")]
mod service;
use std::{env, path::Path, process::ExitCode, time::Duration};

fn run() -> Result<(), String> {
    const USAGE: &str = "usage: shoal --remote /absolute/socket/path [--watch SECONDS (1..3600)]\nwith gui: --remote PATH --gui [--session NAME [--attach]]\nwith gui or service: --remote PATH --dry-run FILE | --validate FILE | --import FILE NAME | --export NAME FILE\nwith service: --remote PATH --session NAME serve|status|watch|explain|result|activate|pause|resume|forget|add|stop [ARG] [--expect TOKEN] [--release] [--json]";
    let args: Vec<_> = env::args().skip(1).collect();
    #[cfg(any(feature = "gui", feature = "service"))]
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
        #[cfg(any(feature = "gui", feature = "service"))]
        [option, file] if option == "--dry-run" => {
            return session::dry_run(path, session::store::load(Path::new(file))?)
                .map_err(|e| e.to_string());
        }
        #[cfg(feature = "gui")]
        [option] if option == "--gui" => return gui::run(path.to_owned(), None, false),
        #[cfg(feature = "gui")]
        [gui, opt, name] if gui == "--gui" && opt == "--session" => {
            return gui::run(path.to_owned(), Some(name.clone()), false);
        }
        #[cfg(feature = "gui")]
        [gui, opt, name, attach]
            if gui == "--gui" && opt == "--session" && attach == "--attach" =>
        {
            return gui::run(path.to_owned(), Some(name.clone()), true);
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
    #[cfg(feature = "service")]
    if let Some(code) = service::cli(env::args().skip(1).collect()) {
        return code.into();
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("shoal: {e}");
            ExitCode::FAILURE
        }
    }
}
