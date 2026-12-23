// Only the disposable host links against the native LV2 stack.
fn main() {
    println!("cargo:rerun-if-changed=src/ladspa/lv2");
    if std::env::var_os("CARGO_FEATURE_LV2").is_none() {
        return;
    }
    compile("src/ladspa/modern/host.cpp", "modern.o", &["json-c", "x11"]);
    println!("cargo:rerun-if-changed=src/ladspa/modern");
    println!("cargo:rerun-if-changed=vendor");
    println!("cargo:rustc-link-arg-bin=shoal-ladspa=-lstdc++");
    compile(
        "src/ladspa/lv2/host.c",
        "host.o",
        &["lilv-0", "serd-0", "json-c", "x11"],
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
    assert!(
        flags.status.success(),
        "lv2 requires lilv, serd, json-c and X11"
    );
    let obj = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join(name);
    let mut cc = std::process::Command::new("cc");
    if name == "modern.o" {
        cc.args(["-std=c++20", "-Ivendor"]);
    } else {
        cc.arg("-std=gnu11");
    }
    cc.args([
        "-Wall", "-Wextra", "-Werror", "-O2", "-fPIC", "-c", src, "-o",
    ])
    .arg(&obj);
    if name == "native.o" {
        if std::env::var_os("CARGO_FEATURE_PRODUCTION").is_some() {
            cc.arg("-DSHOAL_LIVE");
        }
        println!("cargo:rerun-if-env-changed=SHOAL_D5_TRACE");
        println!("cargo:rerun-if-env-changed=SHOAL_D5_TIMINGS");
        if std::env::var_os("SHOAL_D5_TIMINGS").is_some() {
            if name == "modern.o" {
                cc.args(["-std=c++20", "-Ivendor"]);
            } else {
                cc.arg("-std=gnu11");
            }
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
