//! Read a selected PipeWire file as data. No module loading or execution.
use super::*;
use sha2::{Digest, Sha256};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DropIn {
    #[serde(rename = "context.objects")]
    objects: Vec<Object>,
    #[serde(default, rename = "context.modules")]
    modules: Vec<Value>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Object {
    factory: String,
    args: Args,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(rename = "factory.name")]
    factory: String,
    #[serde(rename = "node.name")]
    name: String,
    #[serde(rename = "node.description")]
    label: String,
    #[serde(rename = "media.class")]
    class: String,
    #[serde(rename = "audio.position")]
    channels: Vec<String>,
    #[serde(rename = "monitor.channel-volumes")]
    volumes: Option<bool>,
    #[serde(rename = "monitor.passthrough")]
    passthrough: Option<bool>,
}
pub(super) fn validate_path(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || path.extension().and_then(|x| x.to_str()) != Some("conf")
        || path.to_str().is_none_or(|s| s.contains(['\n', '\r', '\0']))
        || path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err("Select an absolute path to a PipeWire .conf file".into());
    }
    Ok(())
}

// A checkout can mirror the entire XDG tree. Only files selected by PipeWire
// matter, including aliases with a different directory or filename.
pub(super) fn configured_path(path: &Path) -> Result<Option<PathBuf>> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let output = std::process::Command::new("/usr/bin/pw-config")
        .args(["-N", "paths"])
        .output()
        .map_err(|e| format!("Cannot check PipeWire configuration with pw-config · {e}"))?;
    if !output.status.success() {
        return Err("Cannot check PipeWire configuration · run pw-config paths".into());
    }
    match_paths(path, &output.stdout)
}

fn match_paths(path: &Path, bytes: &[u8]) -> Result<Option<PathBuf>> {
    use std::os::unix::fs::MetadataExt;
    let paths: std::collections::BTreeMap<String, PathBuf> =
        serde_json::from_slice(bytes).map_err(|e| format!("Cannot read pw-config paths · {e}"))?;
    if !paths.contains_key("config.path") {
        return Err("No base configuration reported by pw-config".into());
    }
    let source = std::fs::metadata(path).map_err(|e| e.to_string())?;
    for (key, entry) in paths {
        if !key.ends_with("config.path") {
            continue;
        }
        let loaded = std::fs::metadata(&entry)
            .map_err(|e| format!("Cannot check {} · {e}", entry.display()))?;
        if (source.dev(), source.ino()) == (loaded.dev(), loaded.ino()) {
            return Ok(Some(entry));
        }
    }
    Ok(None)
}

fn parse(data: &[u8], path: &Path) -> Result<Library> {
    let file: DropIn =
        serde_json::from_slice(data).map_err(|e| format!("Unsupported drop-in · {e}"))?;
    if !file.modules.is_empty() || file.objects.is_empty() {
        return Err("Expected only virtual device definitions and no modules".into());
    }
    let mut batch = Library::default();
    for obj in file.objects {
        let a = obj.args;
        if obj.factory != "adapter"
            || a.factory != "support.null-audio-sink"
            || a.channels != ["FL", "FR"]
        {
            return Err(format!(
                "{} · only FL/FR null adapters can be imported",
                a.name
            ));
        }
        let mut device = Device::new(a.name, a.label, a.class)?;
        device.channel_volumes = a.volumes;
        device.passthrough = a.passthrough;
        device.imported = true;
        device.source = Some(path.to_owned());
        device.enabled = false;
        batch.devices.push(device);
    }
    batch.validate()?;
    Ok(batch)
}
pub(super) fn read(path: &Path) -> Result<(Library, String)> {
    validate_path(path)?;
    let source = store::read(path)?;
    if source.len() > 256 * 1024 {
        return Err("Drop-in exceeds 256 KiB".into());
    }
    let out = std::process::Command::new("/usr/bin/spa-json-dump")
        .arg(path)
        .output()
        .map_err(|e| format!("Cannot run spa-json-dump · {e}"))?;
    if !out.status.success() || store::read(path)? != source {
        return Err("Cannot parse drop-in or file changed".into());
    }
    let digest = Sha256::new()
        .chain_update(path.as_os_str().as_encoded_bytes())
        .chain_update([0])
        .chain_update(source)
        .finalize();
    Ok((parse(&out.stdout, path)?, format!("{digest:x}")))
}
pub(super) fn preview(path: &Path) -> Result<Value> {
    let (batch, digest) = read(path)?;

    let configured = configured_path(path)?;
    Ok(
        json!({"source":path,"drop_in":configured.is_some(),"configured_path":configured,"digest":digest,"devices":batch.devices}),
    )
}

// Match names from the digest-verified file. Preview UUIDs are ephemeral.
pub(super) fn selected(mut batch: Library, names: Option<Vec<String>>) -> Result<Vec<Device>> {
    if let Some(names) = names {
        let count = names.len();
        let wanted: HashSet<_> = names.into_iter().collect();
        batch.devices.retain(|d| wanted.contains(&d.name));
        if count == 0 || batch.devices.len() != count {
            return Err("Select one or more distinct devices from this preview".into());
        }
    }
    Ok(batch.devices)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn device_import_uses_loaded_files_including_symlinks() {
        let root = std::env::temp_dir().join(session::uuid().unwrap());
        let copy = root.join("dotfiles/pipewire.conf.d/buses.conf");
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::write(&copy, "").unwrap();
        let base = root.join("pipewire.conf");
        std::fs::write(&base, "").unwrap();
        let alias = root.join("99-loaded.conf");
        std::os::unix::fs::symlink(&copy, &alias).unwrap();
        let paths = json!({"config.path":base}).to_string();
        assert_eq!(match_paths(&copy, paths.as_bytes()).unwrap(), None);
        let paths = json!({"config.path":base,"override.3.0.config.path":alias}).to_string();
        assert_eq!(match_paths(&copy, paths.as_bytes()).unwrap(), Some(alias));
        assert!(match_paths(&copy, b"{}").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn selected_virtual_devices() {
        let batch = Library {
            devices: ["a", "b"]
                .map(|n| Device::new(n.into(), n.into(), SINK.into()).unwrap())
                .to_vec(),
        };
        assert_eq!(selected(batch.clone(), None).unwrap(), batch.devices);
        assert_eq!(
            selected(batch.clone(), Some(vec!["b".into()])).unwrap(),
            batch.devices[1..]
        );
        for bad in [vec![], vec!["c".into()], vec!["b".into(), "b".into()]] {
            assert!(selected(batch.clone(), Some(bad)).is_err());
        }
    }
}
