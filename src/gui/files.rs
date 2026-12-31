//! Desktop file selection. The chooser returns a path, never an open writer.
use crate::session::Result;
use eframe::egui::{Context, ViewportCommand};
use std::{
    env,
    path::Path,
    process::{Child, Command, Stdio},
};
use std::{path::PathBuf, time::Duration};

pub(super) fn home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::current_dir().ok())
        .unwrap_or_else(|| "/".into())
}

pub(in crate::gui) struct Browser(Option<Child>);
impl Browser {
    #[cfg(feature = "studio")]
    pub(in crate::gui) fn rack(file: &str, export: bool) -> Result<Self> {
        Self::open(
            file,
            export,
            "Shoal racks | *.json",
            if export {
                "Export rack snapshot"
            } else {
                "Import rack snapshot"
            },
        )
    }
    pub(super) fn performance() -> Result<Self> {
        Self::open(
            &home().join("shoal-performance.csv").to_string_lossy(),
            true,
            "CSV | *.csv",
            "Export Performance history",
        )
    }
    pub(super) fn session(file: &str, export: bool) -> Result<Self> {
        Self::open(
            file,
            export,
            "Shoal sessions | *.json",
            if export {
                "Export saved session"
            } else {
                "Import a Shoal session"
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
        let status = child.try_wait().map_err(|e| e.to_string())?;
        if status.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        match status {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chooser_preserves_spaces_and_distinguishes_cancel_from_failure() {
        for (output, code, expected) in [
            ("/tmp/a file.json", 0, Some("/tmp/a file.json")),
            ("", 1, Some("")),
            ("relative", 0, None),
            ("/tmp/a\n/tmp/b", 0, None),
            ("", 2, None),
        ] {
            let mut child = Command::new("sh")
                .args([
                    "-c",
                    r#"echo "$1"; exit "$2""#,
                    "chooser",
                    output,
                    &code.to_string(),
                ])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            child.wait().unwrap();
            let mut picker = Browser(Some(child));
            let result = picker.poll(&Context::default());
            assert_eq!(result.ok().flatten().as_deref(), expected);
        }
    }
}
