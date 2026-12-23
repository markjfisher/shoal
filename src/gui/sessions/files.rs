//! Desktop file selection. The chooser returns a path, never an open writer.
use super::*;
use std::{
    env,
    path::Path,
    process::{Child, Command, Stdio},
};

pub(super) fn home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::current_dir().ok())
        .unwrap_or_else(|| "/".into())
}

pub(in crate::gui) struct Browser(Option<Child>);
impl Browser {
    pub(super) fn new(file: &str, export: bool) -> Result<Self> {
        Self::open(
            file,
            export,
            "Shoal sessions | *.json",
            if export {
                "Export saved session"
            } else {
                "Open a Shoal session"
            },
        )
    }

    pub(in crate::gui) fn pipewire(file: &str) -> Result<Self> {
        let initial = if file.is_empty() {
            let config = env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home().join(".config"));
            let dir = config.join("pipewire/pipewire.conf.d");
            let start = dir
                .ancestors()
                .find(|d| d.is_dir())
                .unwrap_or(Path::new("/"));
            format!("{}/", start.display())
        } else {
            file.to_owned()
        };
        Self::open(
            &initial,
            false,
            "PipeWire configuration | *.conf",
            "Import virtual audio devices",
        )
    }

    fn open(file: &str, export: bool, filter: &str, title: &str) -> Result<Self> {
        let mut cmd = Command::new("zenity");
        cmd.arg("--file-selection")
            .arg(format!("--file-filter={filter}"))
            .arg("--file-filter=All files | *")
            .arg(format!("--title={title}"));
        if export {
            cmd.arg("--save");
        }
        if Path::new(file).is_absolute() {
            cmd.arg(format!("--filename={file}"));
        }
        // Do not inherit the engine's session override or terminal.
        cmd.env_remove("SHOAL_SESSION_FILE")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map(|child| Self(Some(child)))
            .map_err(|e| format!("Cannot open Zenity ({e}). Enter an absolute path instead."))
    }

    pub(in crate::gui) fn poll(&mut self, ctx: &Context) -> Result<Option<String>> {
        let child = self.0.as_mut().unwrap();
        match child.try_wait().map_err(|e| e.to_string())? {
            None => {
                ctx.request_repaint_after(Duration::from_millis(80));
                Ok(None)
            }
            Some(status) if status.code() == Some(1) => Ok(Some(String::new())),
            Some(status) if !status.success() => Err(format!(
                "Desktop chooser exited ({status}). Enter a path instead."
            )),
            Some(_) => {
                let output = self
                    .0
                    .take()
                    .unwrap()
                    .wait_with_output()
                    .map_err(|e| e.to_string())?;
                let mut path =
                    String::from_utf8(output.stdout).map_err(|_| "Path must be UTF-8")?;
                if path.ends_with('\n') {
                    path.pop();
                }
                if !Path::new(&path).is_absolute() || path.contains(['\n', '\r']) {
                    return Err("Select one absolute filename without line breaks".into());
                }
                Ok(Some(path))
            }
        }
    }
}
impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
