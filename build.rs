// Only the disposable host links against the native LV2 stack.
fn main() {
    println!("cargo:rerun-if-changed=src/ladspa/lv2");
    if std::env::var_os("CARGO_FEATURE_LV2").is_none() {
        return;
    }
    let flags = std::process::Command::new("pkg-config")
        .args(["--cflags", "--libs", "lilv-0", "serd-0", "json-c"])
        .output()
        .expect("pkg-config");
    assert!(flags.status.success(), "lv2 requires lilv, serd and json-c");
    let obj = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("host.o");
    let mut cc = std::process::Command::new("cc");
    cc.args([
        "-std=gnu11",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-O2",
        "-fPIC",
        "-c",
        "src/ladspa/lv2/host.c",
        "-o",
    ])
    .arg(&obj);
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
