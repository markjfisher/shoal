//! Read one explicit XDG drop-in as data. No module loading or execution.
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
pub(super) fn path() -> Result<PathBuf> {
    Ok(store::device_path()?
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("pipewire/pipewire.conf.d/99-custom-sinks.conf"))
}
fn parse(data: &[u8]) -> Result<Library> {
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
        device.enabled = false;
        batch.devices.push(device);
    }
    batch.validate()?;
    Ok(batch)
}
pub(super) fn read() -> Result<(Library, String)> {
    let path = path()?;
    let source = store::read(&path)?;
    if source.len() > 256 * 1024 {
        return Err("Drop-in exceeds 256 KiB".into());
    }
    let out = std::process::Command::new("/usr/bin/spa-json-dump")
        .arg(&path)
        .output()
        .map_err(|e| format!("Cannot run spa-json-dump · {e}"))?;
    if !out.status.success() || store::read(&path)? != source {
        return Err("Cannot parse drop-in or file changed".into());
    }
    Ok((parse(&out.stdout)?, format!("{:x}", Sha256::digest(source))))
}
pub(super) fn preview(current: &Library) -> Result<Value> {
    let (batch, digest) = read()?;
    let mut union = current.clone();
    union.devices.extend(batch.devices.clone());
    union.validate()?;
    Ok(json!({"digest":digest,"devices":batch.devices}))
}
