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
#[cfg(feature = "service-qa")]
mod offline;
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
    const USAGE: &str = "usage: shoal --remote /absolute/socket/path [--watch SECONDS (1..3600)]\nwith gui: --remote PATH --gui [--session NAME [--attach]]\nwith gui or service: --remote PATH --dry-run FILE | --validate FILE | --import FILE NAME | --export NAME FILE\n--preview-upgrade NAME | --upgrade NAME UUID REVISION | --preview-racks FILE [DRAFT]\nwith service: --remote PATH --session NAME serve|status|watch|explain|result|activate|pause|resume|forget|add|stop [ARG] [--expect TOKEN] [--release] [--json]\nprivate fixture: --remote PATH --session NAME serve-muted SERVER_PID [--edit] | rack-map-preview MAP | rack-map MAP --edit --expect TOKEN\ncontrol model: --remote PATH --session NAME serve-model|rack-preview|rack-create|rack-edit|rack-adjust|rack-cancel|rack-commit|rack-stop|rack-restart|rack-recover|rack-remove [ARG] [--edit] [--expect TOKEN] [--json]";
    let args: Vec<_> = env::args().skip(1).collect();
    #[cfg(feature = "service-qa")]
    if args == ["--offline-render"] {
        return offline::run();
    }
    #[cfg(any(feature = "gui", feature = "service"))]
    match args.as_slice() {
        #[cfg(feature = "production")]
        [op, file] if op == "--validate-rack" => {
            let t: shoal::network::Template =
                serde_json::from_slice(&session::store::read(Path::new(file))?)
                    .map_err(|e| e.to_string())?;
            return t.validate();
        }
        #[cfg(feature = "production")]
        [op, name, id, rev] if op == "--recover-live" => {
            let path = session::store::session_path(name)?;
            let doc = session::store::load(&path)?;
            let mut writer = session::store::Editor::open(path.clone(), doc)?;
            if !writer.interrupted()?
                || *id != writer.base.uuid
                || *rev != writer.base.revision.to_string()
                || session::store::read(&path.with_extension("running"))? != id.as_bytes()
            {
                return Err("Stale or missing recovery marker".into());
            }
            let mut held = writer.holds()?;
            held.extend(writer.base.racks.iter().flatten().map(|r| r.plan.id));
            writer.save_holds(&held)?;
            let mut routes = writer.base.routes.clone();
            for r in &mut routes {
                r.paused
                    .get_or_insert_with(|| "Interrupted studio · review before resume".into());
            }
            writer.routing(routes)?;
            writer.running(false)?;
            println!("Recovered with all racks held and routes paused. Review before restarting.");
            return Ok(());
        }
        #[cfg(feature = "studio")]
        [op, name, rest @ ..]
            if op == "--preview-studio" && rest.is_empty()
                || op == "--upgrade-studio" && rest.len() == 2 =>
        {
            let path = session::store::session_path(name)?;
            let s = session::store::load(&path)?;
            if s.schema != 2 {
                return Err("Expected schema 2".into());
            }
            if rest.is_empty() {
                println!(
                    "Schema 2 to 3 · add empty processor chains · offline studio only · preserve previous document"
                );
                println!("--upgrade-studio {name} {} {}", s.uuid, s.revision);
            } else {
                if rest[0] != s.uuid || rest[1] != s.revision.to_string() {
                    return Err("Stale upgrade · preview again".into());
                }
                let mut draft = s.clone();
                draft.schema = 3;
                draft.chains = Some(vec![]);
                let mut editor = session::store::Editor::open(path, s)?;
                if editor.interrupted()? {
                    return Err("Review recovery first".into());
                }
                editor.stage(&draft)?;
            }
            return Ok(());
        }
        [op, name] if op == "--preview-upgrade" => {
            let s = session::store::load(&session::store::session_path(name)?)?;
            s.upgraded()?;
            if s.schema >= 2 {
                println!("Already schema {} · no changes", s.schema);
            } else {
                let revision = s.revision.checked_add(1).ok_or("Revision exhausted")?;
                println!(
                    "Schema 1 → 2 · revision {} → {revision} · add empty rack collection · preserve {} nodes, {} routes, {} bookmarks and previous document",
                    s.revision,
                    s.nodes.len(),
                    s.routes.len(),
                    s.bookmarks.len()
                );
                println!("--upgrade {name} {} {}", s.uuid, s.revision);
            }
            return Ok(());
        }
        [op, name, id, rev] if op == "--upgrade" => {
            let path = session::store::session_path(name)?;
            let base = session::store::load(&path)?;
            if id != &base.uuid || rev != &base.revision.to_string() {
                return Err("Stale upgrade · preview again".into());
            }
            if base.schema >= 2 {
                println!("Already schema {} · no changes", base.schema);
                return Ok(());
            }
            let mut editor = session::store::Editor::open(path, base)?;
            editor.upgrade()?;
            println!("Upgraded to schema 2 · revision {}", editor.base.revision);
            return Ok(());
        }
        [op, file, rest @ ..] if op == "--preview-racks" && rest.len() <= 1 => {
            let base = session::store::load(Path::new(file))?;
            let draft = rest
                .first()
                .map(|path| session::store::load(Path::new(path)))
                .transpose()?;
            let lines = match &draft {
                Some(d) => session::racks::diff(&base, d)?,
                None => session::racks::preview(&base),
            };
            for line in lines {
                println!("{line}");
            }
            let blocked = session::racks::feedback(draft.as_ref().unwrap_or(&base), &[]);
            if !blocked.is_empty() {
                return Err(blocked.join("\n"));
            }
            return Ok(());
        }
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
