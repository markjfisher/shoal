use super::{Result, fingerprint};
use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, openat2};
use std::os::unix::fs::MetadataExt;
use std::{
    fs::{self, File},
    path::{Component, Path, PathBuf},
};

struct Entry {
    path: PathBuf,
    target: Option<PathBuf>,
}

// Never open through the bundle link. Reject redirects in parent components
// as well as the leaf, even if a file changed after enumeration.
fn open_regular(path: &Path, flags: OFlags) -> Result<File> {
    let fd = openat2(
        CWD,
        path,
        flags | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )
    .map_err(|e| format!("{} · {e}", path.display()))?;
    let file = File::from(fd);
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err(format!("Expected a regular file · {}", path.display()));
    }
    Ok(file)
}

fn windows_target(bundle: &Path, link: &Path) -> Result<PathBuf> {
    let name = bundle.file_name().unwrap();
    if link != bundle.join("Contents/x86_64-win").join(name) {
        return Err(format!("Unsupported VST3 symlink · {}", link.display()));
    }
    let loader = bundle
        .join("Contents/x86_64-linux")
        .join(name)
        .with_extension("so");
    open_regular(&loader, OFlags::PATH)
        .map_err(|e| format!("Invalid yabridge Linux loader · {e}"))?;
    let target = fs::read_link(link).map_err(|e| format!("Cannot read yabridge link · {e}"))?;
    // A Wine prefix may be anywhere. Only accept its standard 64-bit VST3
    // tree (including vendor subdirectories), never a relative or chained link.
    if !target.is_absolute()
        || target.file_name() != Some(name)
        || target.components().any(|c| c == Component::ParentDir)
        || !target
            .ancestors()
            .skip(1)
            .any(|p| p.ends_with("drive_c/Program Files/Common Files/VST3"))
    {
        return Err(format!(
            "Unsafe yabridge target · expected an absolute Wine VST3 path for {}",
            name.to_string_lossy()
        ));
    }
    open_windows_module(&target, OFlags::PATH)?;
    Ok(target)
}

fn open_windows_module(target: &Path, flags: OFlags) -> Result<File> {
    let module = open_regular(target, flags)
        .map_err(|e| format!("Invalid yabridge Windows module · {e}"))?;
    let meta = module.metadata().map_err(|e| e.to_string())?;
    if meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o002 != 0 {
        return Err(
            "Unsafe yabridge target · expected a user-owned module without public write access"
                .into(),
        );
    }
    Ok(module)
}

// LV2 support is deliberately restricted to self-contained flat bundles.
// Every regular file participates, including metadata, UI and resources.
fn entries(path: &Path) -> Result<Vec<Entry>> {
    if !path.is_absolute() || path.canonicalize().as_deref().ok() != Some(path) {
        return Err("Missing or redirected plugin bundle".into());
    }
    let mut files = vec![];
    let nested = path.extension().is_some_and(|x| x == "vst3");
    let mut dirs = vec![path.to_owned()];
    let mut count = 0;
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let f = entry.map_err(|e| e.to_string())?;
            let kind = f.file_type().map_err(|e| e.to_string())?;
            count += 1;
            if count > if nested { 4096 } else { 256 } || f.file_name().to_str().is_none() {
                return Err("Invalid or oversized bundle".into());
            }
            if kind.is_file() {
                files.push(Entry {
                    path: f.path(),
                    target: None,
                })
            } else if nested && kind.is_symlink() {
                let link = f.path();
                let target = windows_target(path, &link)?;
                files.push(Entry {
                    path: link,
                    target: Some(target),
                })
            } else if nested
                && kind.is_dir()
                && f.path().strip_prefix(path).unwrap().components().count() < 12
            {
                dirs.push(f.path())
            } else {
                return Err(format!(
                    "Unsupported bundle layout or symlink · {}",
                    f.path().display()
                ));
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}
// The supervisor stamps both the link itself and the regular file behind it.
pub fn bundle_files(path: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in entries(path)? {
        files.push(entry.path);
        files.extend(entry.target);
    }
    Ok(files)
}

pub fn bundle_hash(path: &Path) -> Result<String> {
    bundle_fingerprint(path).map(|(hash, _)| hash)
}

/// Return the digest and whether validation found a yabridge Windows module.
pub fn bundle_fingerprint(path: &Path) -> Result<(String, bool)> {
    use sha2::{Digest, Sha256};
    let mut bridged = false;
    let mut hash = Sha256::new();
    let mut size = 0;
    for Entry { path: f, target } in entries(path)? {
        let flags = OFlags::RDONLY | OFlags::NONBLOCK;
        let mut file = match &target {
            Some(path) => open_windows_module(path, flags)?,
            None => open_regular(&f, flags)?,
        };
        size += file.metadata().map_err(|e| e.to_string())?.len();
        if size > 256 * 1024 * 1024 {
            return Err("Bundle too large".into());
        }
        hash.update(f.strip_prefix(path).unwrap().as_os_str().as_encoded_bytes());
        hash.update([0]);
        if let Some(target) = target {
            // Distinguish redirects even between byte-identical installations.
            bridged = true;
            hash.update(b"yabridge-v1\0");
            hash.update(target.as_os_str().as_encoded_bytes());
            hash.update([0]);
        }
        hash.update(fingerprint(&mut file)?);
    }
    Ok((format!("{:x}", hash.finalize()), bridged))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    struct Fixture {
        root: PathBuf,
        bundle: PathBuf,
        link: PathBuf,
        target: PathBuf,
        loader: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "shoal-bundle-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            let bundle = root.join("yabridge/Example.vst3");
            let loader = bundle.join("Contents/x86_64-linux/Example.so");
            let link = bundle.join("Contents/x86_64-win/Example.vst3");
            let target = root.join("prefix/drive_c/Program Files/Common Files/VST3/Example.vst3");
            for file in [&loader, &link, &target] {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
            }
            fs::write(&loader, b"loader").unwrap();
            fs::write(&target, b"windows").unwrap();
            symlink(&target, &link).unwrap();
            Self {
                root,
                bundle,
                link,
                target,
                loader,
            }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    #[test]
    fn small_bridged_vst3_gets_the_large_plugin_load_window() {
        let f = Fixture::new();
        let mut d = crate::plugins::Descriptor {
            metadata: None,
            format: "VST3".into(),
            sha256: bundle_hash(&f.bundle).unwrap(),
            uid: 0,
            label: "Example".into(),
            name: "Example".into(),
            maker: "Test".into(),
            ports: vec![],
        };
        assert!(d.slow_lifecycle(&f.bundle));
        d.format = "LV2".into();
        assert!(!d.slow_lifecycle(&f.bundle));
        fs::remove_file(&f.link).unwrap();
        d.format = "VST3".into();
        assert!(!d.slow_lifecycle(&f.bundle));
    }

    #[test]
    fn yabridge_tracks_loader_link_and_windows_bytes() {
        let f = Fixture::new();
        let hash = bundle_hash(&f.bundle).unwrap();
        assert_eq!(bundle_fingerprint(&f.bundle).unwrap(), (hash.clone(), true));
        assert_eq!(
            bundle_files(&f.bundle).unwrap(),
            [f.loader.clone(), f.link.clone(), f.target.clone()]
        );
        fs::write(&f.target, b"updated").unwrap();
        assert_ne!(bundle_hash(&f.bundle).unwrap(), hash);
        fs::write(&f.target, b"windows").unwrap();
        assert_eq!(bundle_hash(&f.bundle).unwrap(), hash);
        let other = f.target.parent().unwrap().join("Vendor/Example.vst3");
        fs::create_dir(other.parent().unwrap()).unwrap();
        fs::copy(&f.target, &other).unwrap();
        fs::remove_file(&f.link).unwrap();
        symlink(other, &f.link).unwrap();
        let redirected = bundle_hash(&f.bundle).unwrap();
        assert_ne!(redirected, hash);
        fs::write(&f.loader, b"updated").unwrap();
        assert_ne!(bundle_hash(&f.bundle).unwrap(), redirected);
    }

    #[test]
    fn linked_module_counts_toward_bundle_limit() {
        let f = Fixture::new();
        File::create(&f.target)
            .unwrap()
            .set_len(256 * 1024 * 1024)
            .unwrap();
        assert_eq!(bundle_hash(&f.bundle).unwrap_err(), "Bundle too large");
    }

    #[test]
    fn broken_chained_and_nonregular_targets_fail_closed() {
        let f = Fixture::new();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&f.target, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(
            bundle_hash(&f.bundle)
                .unwrap_err()
                .contains("Unsafe yabridge")
        );
        fs::remove_file(&f.target).unwrap();
        assert!(
            bundle_hash(&f.bundle)
                .unwrap_err()
                .contains("Windows module")
        );
        symlink(&f.loader, &f.target).unwrap();
        assert!(bundle_files(&f.bundle).is_err());
        fs::remove_file(&f.target).unwrap();
        fs::create_dir(&f.target).unwrap();
        assert!(bundle_hash(&f.bundle).is_err());
        fs::remove_dir(&f.target).unwrap();
        let dir = f.target.parent().unwrap();
        fs::remove_dir(dir).unwrap();
        fs::write(f.root.join("Example.vst3"), b"redirect").unwrap();
        symlink(&f.root, dir).unwrap();
        assert!(bundle_hash(&f.bundle).is_err());
    }

    #[test]
    fn only_paired_windows_slot_and_standard_wine_target_allowed() {
        let f = Fixture::new();
        fs::remove_file(&f.link).unwrap();
        for wrong in [
            PathBuf::from("Example.vst3"),
            f.root.join("Example.vst3"),
            f.target.with_file_name("Other.vst3"),
            f.target.with_file_name("../Example.vst3"),
        ] {
            symlink(wrong, &f.link).unwrap();
            assert!(
                bundle_hash(&f.bundle)
                    .unwrap_err()
                    .contains("Unsafe yabridge")
            );
            fs::remove_file(&f.link).unwrap();
        }
        symlink(&f.target, f.bundle.join("extra")).unwrap();
        assert!(bundle_hash(&f.bundle).is_err());
        fs::remove_file(f.bundle.join("extra")).unwrap();
        symlink(&f.target, &f.link).unwrap();
        fs::remove_file(&f.loader).unwrap();
        assert!(bundle_hash(&f.bundle).is_err());
        symlink(&f.target, &f.loader).unwrap();
        assert!(bundle_hash(&f.bundle).is_err());
        let lv2 = f.root.join("Example.lv2");
        fs::create_dir(&lv2).unwrap();
        symlink(&f.target, lv2.join("Example.vst3")).unwrap();
        assert!(bundle_hash(&lv2).is_err());
    }

    #[test]
    fn native_bundle_hashes_keep_the_original_encoding() {
        use sha2::{Digest, Sha256};
        let f = Fixture::new();
        fs::remove_file(&f.link).unwrap();
        for (bundle, name) in [
            (f.bundle.clone(), "Contents/x86_64-linux/Example.so"),
            (f.root.join("Example.lv2"), "Example.so"),
        ] {
            fs::create_dir_all(&bundle).unwrap();
            fs::write(bundle.join(name), b"loader").unwrap();
            let input = format!("{name}\0{:x}", Sha256::digest(b"loader"));
            assert_eq!(
                bundle_hash(&bundle).unwrap(),
                format!("{:x}", Sha256::digest(input))
            );
        }
    }

    #[test]
    #[ignore = "set SHOAL_TEST_YABRIDGE to a local bundle for read-only fingerprinting"]
    fn installed_yabridge() {
        let path = PathBuf::from(std::env::var_os("SHOAL_TEST_YABRIDGE").unwrap());
        let hash = bundle_hash(&path).unwrap();
        assert_eq!(hash, bundle_hash(&path).unwrap());
        println!("bundle hash {hash}");
    }
}
