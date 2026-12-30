//! Independent headless routing authority. Disk and IPC are confined to the
//! coordinator and its client threads, away from the PipeWire dispatch loop.
pub mod canvas;
pub(crate) mod ipc;
mod manager;
mod plan;
#[cfg(feature = "studio")]
pub(crate) mod transfer;
use crate::{
    feed::{Feed, Phase, View},
    graph::Graph,
    model::{Facts, Token},
    patch::{self, Pair, Plan},
    session::{
        self, Result, Route, Session,
        store::{self, Editor},
    },
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    },
    time::{Duration, Instant},
};

fn error(code: u8, why: &str) -> Value {
    json!({"version":1,"code":code,"message":why})
}
fn print(value: &Value, machine: bool) -> u8 {
    if machine {
        println!("{value}");
    } else {
        if let Some(msg) = value["message"].as_str() {
            println!("{msg}");
        }
        if let Some(token) = value["expect"].as_str() {
            println!(
                "{} · {} · {} · revision {} · generation {} observation {}",
                value["session"].as_str().unwrap(),
                value["service"].as_str().unwrap(),
                value["phase"],
                value["revision"],
                value["generation"],
                value["observation"]
            );
            println!("--expect {token}");
        }
        for key in ["fault", "pending"] {
            if !value[key].is_null() {
                println!("{key} · {}", value[key]);
            }
        }
        if let Some(rows) = value["muted_workers"].as_array() {
            if value["live_studio"].is_object() {
                println!(
                    "Live studio · render permitted on {} of {} racks",
                    rows.iter()
                        .filter(|w| w["render_permitted"] == true)
                        .count(),
                    rows.len()
                );
            } else if value["private_diagnostic"] == true {
                println!("Private diagnostic · inspect per-rack render permissions");
            } else {
                println!(
                    "Private fixture · safety mute forced · managed routing enabled {}",
                    value["fixture_routing"]
                );
            }
            for r in rows {
                println!(
                    "{} {} · {} · PID {} · callbacks {} · links {} · fault {} · next {}",
                    r["id"],
                    r["name"],
                    r["state"],
                    r["pid"],
                    r["callbacks"],
                    r["links"],
                    r["fault"],
                    r["next"]
                );
            }
        }
        if let Some(racks) = value["racks"].as_array() {
            println!(
                "Model only · routing disabled · safety muted · edits enabled: {}",
                value["model_edit"]
            );
            for r in racks {
                println!(
                    "{} · {} · {} · generation {} · next {}",
                    r["id"], r["committed"]["name"], r["state"], r["generation"], r["next"]
                );
                let ack = &r["model_ack"];
                println!(
                    "  committed {}\n  transient {} · fault {}",
                    r["committed"]["plan"], r["transient"], r["fault"]
                );
                if ack.is_null() {
                    println!("  no confirmed model target");
                } else {
                    println!(
                        "  model acknowledgement · sequence {} revision {}",
                        ack["sequence"], ack["revision"]
                    );
                    if ack["target"] != r["committed"] {
                        println!("  previous target {}", ack["target"])
                    }
                }
                println!("  binding absent · audio applied unknown · no audio ramp");
            }
        }
        for row in value["routes"].as_array().into_iter().flatten() {
            println!(
                "{} · {} · {} · {}\n  {} to {}\n  matches {} · links {} · last {}",
                row["intent"]["key"].as_str().unwrap(),
                row["state"].as_str().unwrap(),
                row["reason"].as_str().unwrap(),
                row["next"].as_str().unwrap(),
                row["intent"]["output"],
                row["intent"]["input"],
                row["pair"],
                row["links"],
                row["last"]
            );
            if value["explain"] == true {
                println!("  selectors {}", row["selectors"]);
            }
        }
        if let Some(lines) = value["plan"].as_array() {
            for l in lines {
                println!("{}", l.as_str().unwrap());
            }
        }
        if let Some(result) = value.get("result") {
            println!("Result {result}");
        }
    }
    value["code"].as_u64().unwrap_or(2) as u8
}

pub fn cli(mut args: Vec<String>) -> Option<u8> {
    let machine = args.last().is_some_and(|s| s == "--json");
    if machine {
        args.pop();
    }
    if let [flag, file] = args.as_slice()
        && flag == "--validate"
    {
        return Some(print(
            &match store::load(Path::new(file)) {
                Ok(s) => {
                    json!({"version":1,"code":0,"uuid":s.uuid,"revision":s.revision,"routes_count":s.routes.len(),"message":format!("Valid schema {} · {} · revision {} · {} nodes, {} routes, {} bookmarks",s.schema,s.uuid,s.revision,s.nodes.len(),s.routes.len(),s.bookmarks.len())})
                }
                Err(e) => error(2, &e),
            },
            machine,
        ));
    }
    if let [remote, path, dry, file] = args.as_slice()
        && remote == "--remote"
        && dry == "--dry-run"
    {
        let v = match store::load(Path::new(file)) {
            Ok(s) if Path::new(path).is_absolute() => plan::offline(Path::new(path), s),
            Ok(_) => error(2, "Expected absolute remote"),
            Err(e) => error(2, &e),
        };
        if !machine && v.get("plan").is_some() {
            for line in v["plan"].as_array().unwrap() {
                println!("{}", line.as_str().unwrap());
            }
            return Some(v["code"].as_u64().unwrap() as u8);
        }
        return Some(print(&v, machine));
    }
    let [flag, path, session_flag, name, op, rest @ ..] = args.as_slice() else {
        return None;
    };
    if flag != "--remote" || session_flag != "--session" {
        return None;
    }
    let bad = |why: &str| Some(print(&error(2, why), machine));
    if !Path::new(path).is_absolute() || store::session_path(name).is_err() {
        return bad("Invalid remote or session name");
    }
    let remote = Path::new(path)
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from(path));
    let studio = cfg!(feature = "studio") && op == "serve-studio";
    #[cfg(feature = "production")]
    if op == "serve-live" {
        let [pid, digest] = rest else {
            return bad("Expected server PID and reviewed session SHA256");
        };
        let Ok(pid) = pid.parse() else {
            return bad("Invalid PID");
        };
        return Some(
            match manager::run(remote, name, None, Some((pid, true)), true, Some(digest)) {
                Ok(()) => 0,
                Err(e) => print(&error(4, &e), machine),
            },
        );
    }
    if op == "serve-muted" || studio {
        let [pid, options @ ..] = rest else {
            return bad("Expected private M0 server PID");
        };
        if !options.is_empty() && options != ["--edit"] {
            return bad("Expected private server PID and optional --edit");
        }
        let Ok(pid) = pid.parse() else {
            return bad("Invalid PID");
        };
        return Some(
            match manager::run(
                remote,
                name,
                None,
                Some((pid, !options.is_empty())),
                studio,
                None,
            ) {
                Ok(()) => 0,
                Err(e) => print(&error(4, &e), machine),
            },
        );
    }
    let model = op == "serve-model";
    if (op == "serve" || model) && (rest.is_empty() || (model && rest == ["--edit"])) {
        return Some(
            match manager::run(
                remote,
                name,
                model.then_some(!rest.is_empty()),
                None,
                false,
                None,
            ) {
                Ok(()) => 0,
                Err(e) => print(&error(4, &e), machine),
            },
        );
    }
    let mut msg = ipc::Message {
        edit: false,
        version: 1,
        remote,
        session: name.clone(),
        op: op.clone(),
        expect: None,
        argument: None,
        release: false,
    };
    let mut iter = rest.iter();
    while let Some(word) = iter.next() {
        match word.as_str() {
            "--edit" if !msg.edit => msg.edit = true,
            "--expect" if msg.expect.is_none() => msg.expect = iter.next().cloned(),
            "--release"
                if matches!(
                    op.as_str(),
                    "forget"
                        | "rack-preview"
                        | "rack-edit"
                        | "rack-stop"
                        | "stop"
                        | "disconnect"
                        | "unlink-external"
                        | "patch"
                        | "patch-once"
                ) =>
            {
                msg.release = true
            }
            _ if msg.argument.is_none() && !word.starts_with("--") => {
                msg.argument = Some(
                    if let Some(path) = word.strip_prefix('@')
                        && matches!(
                            op.as_str(),
                            "rack-create"
                                | "rack-edit"
                                | "rack-preview"
                                | "rack-map-preview"
                                | "rack-map"
                                | "layout"
                        )
                    {
                        match store::read(Path::new(path))
                            .and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()))
                        {
                            Ok(data) => data,
                            Err(e) => return bad(&e),
                        }
                    } else {
                        word.clone()
                    },
                )
            }
            _ => return bad("Invalid arguments"),
        }
    }
    Some(ipc::client(msg, machine).unwrap_or_else(|e| print(&error(4, &e), machine)))
}
