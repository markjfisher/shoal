// Only the disposable host links against the native LV2 stack.
fn main() {
    println!("cargo:rerun-if-changed=src/ladspa/lv2");
    if std::env::var_os("CARGO_FEATURE_OWNER_PREVIEW").is_some() {
        println!("cargo:rerun-if-env-changed=SHOAL_OWNER_PROFILE");
        let out =
            std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("studio.json");
        let bytes = std::env::var_os("SHOAL_OWNER_PROFILE")
            .map(|path| {
                println!("cargo:rerun-if-changed={}", path.display());
                std::fs::read(path).expect("owner profile")
            })
            .unwrap_or_default();
        std::fs::write(out, bytes).unwrap();
    }
    if std::env::var_os("CARGO_FEATURE_LV2").is_none() {
        return;
    }
    compile(
        "src/ladspa/lv2/host.c",
        "host.o",
        &["lilv-0", "serd-0", "json-c"],
    );
    if std::env::var_os("CARGO_FEATURE_PRIVATE_D5").is_some() {
        println!("cargo:rerun-if-changed=src/service/worker");
        compile(
            "src/service/worker/native.c",
            "native.o",
            &["libpipewire-0.3"],
        );
    }
}
fn compile(src: &str, name: &str, libs: &[&str]) {
    let flags = std::process::Command::new("pkg-config")
        .args(["--cflags", "--libs"])
        .args(libs)
        .output()
        .expect("pkg-config");
    assert!(flags.status.success(), "lv2 requires lilv, serd and json-c");
    let obj = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join(name);
    let mut cc = std::process::Command::new("cc");
    cc.args([
        "-std=gnu11",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-O2",
        "-fPIC",
        "-c",
        src,
        "-o",
    ])
    .arg(&obj);
    if name == "native.o" {
        if std::env::var_os("CARGO_FEATURE_OWNER_PREVIEW").is_some() {
            cc.arg("-DSHOAL_OWNER");
        }
        println!("cargo:rerun-if-env-changed=SHOAL_D5_TRACE");
        println!("cargo:rerun-if-env-changed=SHOAL_D5_TIMINGS");
        if std::env::var_os("SHOAL_D5_TIMINGS").is_some() {
            cc.args(["-DSHOAL_D5_TRACE", "-DSHOAL_D5_TIMINGS"]);
        } else if std::env::var_os("SHOAL_D5_TRACE").is_some() {
            cc.arg("-DSHOAL_D5_TRACE");
        }
    }
    println!("cargo:rustc-link-arg-bin=shoal-ladspa={}", obj.display());
    for f in String::from_utf8(flags.stdout).unwrap().split_whitespace() {
        if f.starts_with("-l") || f.starts_with("-L") {
            println!("cargo:rustc-link-arg-bin=shoal-ladspa={f}");
        } else {
            cc.arg(f);
        }
    }
    assert!(cc.status().unwrap().success());
}
